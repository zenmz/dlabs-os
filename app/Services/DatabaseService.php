<?php

namespace App\Services;

use App\Models\Project;
use Illuminate\Database\Connection;
use Illuminate\Support\Facades\Config;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Str;

class DatabaseService
{
    private const ENGINES = ['mariadb', 'pgsql'];

    public function createForProject(Project $project, ?string $engine = null): array
    {
        $engine = $this->normalizeEngine($engine ?: $project->db_engine);
        $dbName = $this->sanitize($project->slug ?: $project->name);
        $dbUser = $dbName . '_usr';
        $password = Str::random(16);

        if ($engine === 'pgsql') {
            $this->createPostgresDatabase($dbName, $dbUser, $password);
        } else {
            $this->createMysqlDatabase($dbName, $dbUser, $password);
        }

        $config = $this->connectionConfig($engine);

        $project->update([
            'db_engine'   => $engine,
            'db_host'     => $config['host'] ?? '127.0.0.1',
            'db_port'     => (int) ($config['port'] ?? $this->defaultPort($engine)),
            'db_name'     => $dbName,
            'db_user'     => $dbUser,
            'db_password' => $password,
        ]);

        return compact('dbName', 'dbUser', 'password', 'engine');
    }

    /**
     * Bikin database dengan nama/user arbitrary (tidak terikat kolom db_* di tabel projects) —
     * dipakai untuk project yang butuh lebih dari satu database (lihat DWebEnvProjectDatabase).
     */
    public function createNamed(string $engine, string $dbName, string $dbUser): array
    {
        $engine = $this->normalizeEngine($engine);
        $password = Str::random(16);

        if ($engine === 'pgsql') {
            $this->createPostgresDatabase($dbName, $dbUser, $password);
        } else {
            $this->createMysqlDatabase($dbName, $dbUser, $password);
        }

        $config = $this->connectionConfig($engine);

        return [
            'dbName'   => $dbName,
            'dbUser'   => $dbUser,
            'password' => $password,
            'engine'   => $engine,
            'host'     => $config['host'] ?? '127.0.0.1',
            'port'     => (int) ($config['port'] ?? $this->defaultPort($engine)),
        ];
    }

    public function dropForProject(Project $project): void
    {
        if (!$project->db_name) {
            return;
        }

        if ($this->engineForProject($project) === 'pgsql') {
            $this->dropPostgresDatabase($project);
        } else {
            $this->dropMysqlDatabase($project);
        }

        $project->update([
            'db_name' => null,
            'db_user' => null,
            'db_password' => null,
        ]);
    }

    public function resetPassword(Project $project): string
    {
        $password = Str::random(16);

        if ($this->engineForProject($project) === 'pgsql') {
            $conn = $this->connection('pgsql');
            $conn->statement('ALTER ROLE ' . $this->quoteIdentifier($project->db_user) . ' WITH PASSWORD ' . $this->quoteLiteral($conn, $password));
        } else {
            $conn = $this->connection('mariadb');
            $conn->statement("ALTER USER '{$project->db_user}'@'localhost' IDENTIFIED BY " . $this->quoteLiteral($conn, $password));
            $conn->statement('FLUSH PRIVILEGES');
        }

        $project->update(['db_password' => $password]);

        return $password;
    }

    public function listDatabases(string $engine = 'mariadb'): array
    {
        $engine = $this->normalizeEngine($engine);
        $conn = $this->connection($engine);

        return $engine === 'pgsql'
            ? $conn->select('SELECT datname AS database_name FROM pg_database WHERE datistemplate = false ORDER BY datname')
            : $conn->select('SHOW DATABASES');
    }

    public function getDatabaseSize(Project $project): string
    {
        if (!$project->db_name) {
            return '< 1 MB';
        }

        if ($this->engineForProject($project) === 'pgsql') {
            $rows = $this->connection('pgsql')->select('SELECT pg_database_size(?) AS bytes', [$project->db_name]);
            return $this->formatBytes((int) ($rows[0]->bytes ?? 0));
        }

        $rows = $this->connection('mariadb')->select("
            SELECT ROUND(SUM(data_length + index_length) / 1024 / 1024, 2) AS size_mb
            FROM information_schema.tables
            WHERE table_schema = ?
        ", [$project->db_name]);

        $mb = $rows[0]->size_mb ?? 0;

        return $mb ? "{$mb} MB" : '< 1 MB';
    }

    public function getTableCount(Project $project): int
    {
        if (!$project->db_name) {
            return 0;
        }

        if ($this->engineForProject($project) === 'pgsql') {
            $conn = $this->projectPostgresConnection($project);
            $rows = $conn->select("
                SELECT COUNT(*) AS cnt
                FROM information_schema.tables
                WHERE table_schema = 'public'
                  AND table_type = 'BASE TABLE'
            ");

            return (int) ($rows[0]->cnt ?? 0);
        }

        $rows = $this->connection('mariadb')->select('SELECT COUNT(*) as cnt FROM information_schema.tables WHERE table_schema = ?', [$project->db_name]);

        return (int) ($rows[0]->cnt ?? 0);
    }

    public function supportedEngines(): array
    {
        return self::ENGINES;
    }

    /**
     * Buka koneksi ke database mana pun di server yang sama (dipakai plugin DTabula).
     */
    public function connectionFor(string $engine, ?string $database = null): Connection
    {
        $engine = $this->normalizeEngine($engine);

        if (!$database) {
            return $this->connection($engine);
        }

        $name = 'dtabula_' . $engine . '_' . $this->sanitize($database);
        $config = $this->connectionConfig($engine);
        $config['database'] = $database;

        Config::set("database.connections.{$name}", $config);
        DB::purge($name);

        return DB::connection($name);
    }

    private function createMysqlDatabase(string $dbName, string $dbUser, string $password): void
    {
        $conn = $this->connection('mariadb');

        $conn->statement("CREATE DATABASE IF NOT EXISTS `{$dbName}` CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci");
        $conn->statement("CREATE USER IF NOT EXISTS '{$dbUser}'@'localhost' IDENTIFIED BY " . $this->quoteLiteral($conn, $password));
        $conn->statement("ALTER USER '{$dbUser}'@'localhost' IDENTIFIED BY " . $this->quoteLiteral($conn, $password));
        $conn->statement("GRANT ALL PRIVILEGES ON `{$dbName}`.* TO '{$dbUser}'@'localhost'");
        $conn->statement('FLUSH PRIVILEGES');
    }

    private function createPostgresDatabase(string $dbName, string $dbUser, string $password): void
    {
        $conn = $this->connection('pgsql');

        $roleIdentifier  = $this->quoteIdentifier($dbUser);
        $passwordLiteral = $this->quoteLiteral($conn, $password);

        $roleExists = $conn->selectOne(
            'SELECT 1 FROM pg_catalog.pg_roles WHERE rolname = ?', [$dbUser]
        );

        if ($roleExists) {
            $conn->statement("ALTER ROLE {$roleIdentifier} WITH LOGIN PASSWORD {$passwordLiteral}");
        } else {
            $conn->statement("CREATE ROLE {$roleIdentifier} LOGIN PASSWORD {$passwordLiteral}");
        }

        $exists = $conn->selectOne('SELECT 1 FROM pg_database WHERE datname = ?', [$dbName]);

        if (!$exists) {
            $conn->statement(
                'CREATE DATABASE ' . $this->quoteIdentifier($dbName)
                . ' OWNER ' . $roleIdentifier . " ENCODING 'UTF8'"
            );
        }

        $conn->statement(
            'GRANT ALL PRIVILEGES ON DATABASE ' . $this->quoteIdentifier($dbName) . ' TO ' . $roleIdentifier
        );

        // Grant schema public diperlukan untuk PostgreSQL 15+ (default privilege CREATE dicabut)
        $tempConn = 'project_pgsql_setup_' . $dbName;
        $config            = $this->connectionConfig('pgsql');
        $config['database'] = $dbName;
        Config::set("database.connections.{$tempConn}", $config);
        DB::purge($tempConn);
        DB::connection($tempConn)->statement("GRANT ALL ON SCHEMA public TO {$roleIdentifier}");
        DB::purge($tempConn);
    }

    private function dropMysqlDatabase(Project $project): void
    {
        $conn = $this->connection('mariadb');

        $conn->statement("DROP DATABASE IF EXISTS `{$project->db_name}`");
        $conn->statement("DROP USER IF EXISTS '{$project->db_user}'@'localhost'");
        $conn->statement('FLUSH PRIVILEGES');
    }

    private function dropPostgresDatabase(Project $project): void
    {
        $conn = $this->connection('pgsql');

        $conn->statement('SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname = ? AND pid <> pg_backend_pid()', [$project->db_name]);
        $conn->statement('DROP DATABASE IF EXISTS ' . $this->quoteIdentifier($project->db_name));
        $conn->statement('DROP ROLE IF EXISTS ' . $this->quoteIdentifier($project->db_user));
    }

    private function projectPostgresConnection(Project $project): Connection
    {
        $name = 'project_pgsql_' . $project->id;
        $config = $this->connectionConfig('pgsql');
        $config['database'] = $project->db_name;

        Config::set("database.connections.{$name}", $config);
        DB::purge($name);

        return DB::connection($name);
    }

    private function connection(string $engine): Connection
    {
        return DB::connection($this->connectionName($engine));
    }

    private function connectionConfig(string $engine): array
    {
        return config('database.connections.' . $this->connectionName($engine), []);
    }

    private function connectionName(string $engine): string
    {
        return $engine === 'pgsql' ? 'project_pgsql' : 'project_mysql';
    }

    private function engineForProject(Project $project): string
    {
        return $this->normalizeEngine($project->db_engine ?: 'mariadb');
    }

    private function normalizeEngine(?string $engine): string
    {
        return in_array($engine, self::ENGINES, true) ? $engine : 'mariadb';
    }

    private function defaultPort(string $engine): int
    {
        return $engine === 'pgsql' ? 5432 : 3306;
    }

    private function sanitize(string $name): string
    {
        return preg_replace('/[^a-z0-9_]/', '_', strtolower($name));
    }

    private function quoteIdentifier(string $identifier): string
    {
        return '"' . str_replace('"', '""', $identifier) . '"';
    }

    private function quoteLiteral(Connection $connection, string $value): string
    {
        return $connection->getPdo()->quote($value);
    }

    private function formatBytes(int $bytes): string
    {
        if ($bytes < 1024 * 1024) {
            return '< 1 MB';
        }

        return round($bytes / 1024 / 1024, 2) . ' MB';
    }
}
