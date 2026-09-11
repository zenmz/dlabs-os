<?php

namespace App\Models;

use App\Contracts\ProjectDomainResolver;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Database\Eloquent\Relations\HasMany;
use Illuminate\Support\Facades\Storage;

class Project extends Model
{
    private const DEFAULT_HERO_IMAGE = 'https://images.unsplash.com/photo-1506905925346-21bda4d32df4?auto=format&fit=crop&w=1600&q=70';

    protected $fillable = [
        'name',
        'slug',
        'description',
        'types',
        'icon_path',
        'hero_image_path',
        'path',
        'php_version',
        'db_engine',
        'db_host',
        'db_port',
        'db_name',
        'db_user',
        'db_password',
        'redis_enabled',
        'redis_prefix',
        'ai_provider',
        'ai_model',
        'ai_system_message',
        'ai_mcp_endpoints',
    ];

    protected $appends = [
        'icon_url',
        'hero_image_url',
        'domain',
    ];

    // db_password ter-cast 'encrypted' tapi itu cuma proteksi at-rest — tanpa
    // $hidden, Eloquent tetap men-decrypt & mengirim plaintext-nya di SETIAP
    // response JSON model ini (bukan cuma sekali saat create).
    protected $hidden = [
        'db_password',
    ];

    protected function casts(): array
    {
        return [
            'ai_mcp_endpoints' => 'array',
            'db_password' => 'encrypted',
            'redis_enabled' => 'boolean',
            'types' => 'array',
        ];
    }

    public function getIconUrlAttribute(): ?string
    {
        return $this->icon_path ? Storage::disk('public')->url($this->icon_path) : null;
    }

    public function getHeroImageUrlAttribute(): string
    {
        return $this->hero_image_path
            ? Storage::disk('public')->url($this->hero_image_path)
            : self::DEFAULT_HERO_IMAGE;
    }

    public function hasDatabase(): bool
    {
        return ! empty($this->db_name);
    }

    /**
     * Turunkan slug unik dari label bebas (mis. "Website https://bht.id" →
     * "website-https-bht-id") — dipakai sebagai identitas teknis (nama folder di
     * disk, subdomain `.test`) supaya kolom `name` (label tampilan) tidak perlu
     * dipaksa alpha_dash lagi. Tabrakan diselesaikan dengan suffix -2, -3, dst.
     */
    public static function makeUniqueSlug(string $raw): string
    {
        $base = trim((string) preg_replace('/[^a-z0-9]+/', '-', strtolower($raw)), '-');
        $base = $base !== '' ? $base : 'project';

        $slug = $base;
        $i = 2;
        while (static::where('slug', $slug)->exists()) {
            $slug = "{$base}-{$i}";
            $i++;
        }

        return $slug;
    }

    public function hasRedis(): bool
    {
        return (bool) $this->redis_enabled && ! empty($this->redis_prefix);
    }

    public function redisPrefix(): string
    {
        return rtrim((string) $this->redis_prefix, ':').':';
    }

    public function processes(): HasMany
    {
        return $this->hasMany(ProjectProcess::class);
    }

    // Relasi workspaces()/domains()/rootDomain() dimiliki plugin web-env (DWebEnv)
    // dan didaftarkan ke model ini lewat Project::resolveRelationUsing() di
    // DWebEnvServiceProvider — core tidak menyimpan referensi ke model plugin.
    // Sejak Fase C, asosiasi workspace pindah ke tabel dwebenv_workspace_project
    // (milik DWebEnv) — tabel core `projects` TIDAK lagi punya kolom/FK workspace_id.

    public function getDomainAttribute(): ?string
    {
        return app(ProjectDomainResolver::class)->rootDomainName($this);
    }

    public function getDomainUrlAttribute(): string
    {
        return 'http://'.$this->domain;
    }

    public function getDbEngineLabelAttribute(): string
    {
        return match ($this->db_engine ?: 'mariadb') {
            'pgsql' => 'PostgreSQL',
            default => 'MariaDB',
        };
    }
}
