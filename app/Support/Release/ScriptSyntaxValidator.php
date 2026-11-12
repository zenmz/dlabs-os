<?php

namespace App\Support\Release;

class ScriptSyntaxValidator
{
    /**
     * Validasi sintaks dan konstruksi PowerShell install.ps1 untuk instalasi rilis native Windows.
     */
    public function validatePowerShell(string $content): array
    {
        $errors = [];

        if (trim($content) === '') {
            $errors[] = 'Skrip PowerShell kosong.';

            return $errors;
        }

        // 1. Keseimbangan tanda kurung kurawal dan kurung biasa
        $braceBalance = substr_count($content, '{') - substr_count($content, '}');
        if ($braceBalance !== 0) {
            $errors[] = "Kurung kurawal tidak seimbang (selisih {$braceBalance}).";
        }

        $parenBalance = substr_count($content, '(') - substr_count($content, ')');
        if ($parenBalance !== 0) {
            $errors[] = "Tanda kurung biasa tidak seimbang (selisih {$parenBalance}).";
        }

        // 2. Keseimbangan tanda kutip (string tidak tertutup)
        $singleQuotes = substr_count($content, "'");
        if ($singleQuotes % 2 !== 0) {
            $errors[] = 'Terdapat tanda petik tunggal (\') yang tidak tertutup.';
        }

        $doubleQuotes = substr_count($content, '"');
        if ($doubleQuotes % 2 !== 0) {
            $errors[] = 'Terdapat tanda petik ganda (") yang tidak tertutup.';
        }

        // 3. Elemen bootstrap wajib untuk eksekusi yang andal di Windows
        if (! str_contains($content, '$PSScriptRoot')) {
            $errors[] = 'Variabel $PSScriptRoot tidak ditemukan; skrip tidak dapat menentukan direktori relatif.';
        }

        if (! str_contains($content, '$ErrorActionPreference = "Stop"')) {
            $errors[] = 'Opsi $ErrorActionPreference = "Stop" wajib disetel agar kegagalan instalasi tidak ditelan.';
        }

        if (! str_contains($content, 'env:init')) {
            $errors[] = 'Panggilan artisan env:init wajib ada untuk menginisialisasi berkas .env.';
        }

        if (! str_contains($content, 'migrate --force')) {
            $errors[] = 'Panggilan artisan migrate --force wajib ada untuk inisialisasi basis data.';
        }

        if (! str_contains($content, 'runner:install')) {
            $errors[] = 'Panggilan artisan runner:install wajib ada untuk mendaftarkan task scheduler drunnerd.';
        }

        return $errors;
    }

    /**
     * Validasi sintaks POSIX shell install.sh untuk rilis Linux & macOS.
     */
    public function validatePosixShell(string $content): array
    {
        $errors = [];

        if (trim($content) === '') {
            $errors[] = 'Skrip shell kosong.';

            return $errors;
        }

        $lines = explode("\n", trim($content));
        $firstLine = trim($lines[0] ?? '');

        if (! str_starts_with($firstLine, '#!/') || ! str_contains($firstLine, 'sh')) {
            $errors[] = "Shebang tidak valid: '{$firstLine}' (wajib dimulai dengan #!/bin/sh atau #!/usr/bin/env bash).";
        }

        if (! str_contains($content, 'set -eu') && ! str_contains($content, 'set -e')) {
            $errors[] = 'Skrip tidak menyetel mode aman set -e / set -eu.';
        }

        return $errors;
    }

    /**
     * Validasi shim batch Windows (.cmd) agar menggunakan %~dp0 untuk pemanggilan path relatif.
     */
    public function validateCmdShim(string $content): array
    {
        $errors = [];

        if (! str_contains($content, '%~dp0')) {
            $errors[] = 'Shim .cmd wajib merujuk direktori relatifnya sendiri menggunakan %~dp0.';
        }

        return $errors;
    }
}
