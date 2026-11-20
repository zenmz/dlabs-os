<?php

use Illuminate\Contracts\Encryption\DecryptException;
use Illuminate\Database\Migrations\Migration;
use Illuminate\Support\Facades\Crypt;
use Illuminate\Support\Facades\DB;

return new class extends Migration
{
    public function up(): void
    {
        $rows = DB::table('projects')->whereNotNull('db_password')->get(['id', 'db_password']);

        foreach ($rows as $row) {
            if ($row->db_password === '' || $row->db_password === null) {
                continue;
            }

            try {
                Crypt::decryptString($row->db_password);

                continue;
            } catch (DecryptException) {
                // Not encrypted yet — encrypt and update.
            }

            DB::table('projects')
                ->where('id', $row->id)
                ->update(['db_password' => Crypt::encryptString($row->db_password)]);
        }
    }

    public function down(): void
    {
        $rows = DB::table('projects')->whereNotNull('db_password')->get(['id', 'db_password']);

        foreach ($rows as $row) {
            if ($row->db_password === '' || $row->db_password === null) {
                continue;
            }

            try {
                $plain = Crypt::decryptString($row->db_password);
                DB::table('projects')
                    ->where('id', $row->id)
                    ->update(['db_password' => $plain]);
            } catch (DecryptException) {
                // Already plaintext — leave as is.
            }
        }
    }
};
