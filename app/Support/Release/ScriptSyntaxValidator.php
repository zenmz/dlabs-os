<?php

namespace App\Support\Release;

class ScriptSyntaxValidator
{
    /** Validate syntax and required constructs of the Windows install.ps1. */
    public function validatePowerShell(string $content): array
    {
        $errors = [];

        if (trim($content) === '') {
            $errors[] = 'PowerShell script is empty.';

            return $errors;
        }

        $braceBalance = substr_count($content, '{') - substr_count($content, '}');
        if ($braceBalance !== 0) {
            $errors[] = "Unbalanced braces (difference {$braceBalance}).";
        }

        $parenBalance = substr_count($content, '(') - substr_count($content, ')');
        if ($parenBalance !== 0) {
            $errors[] = "Unbalanced parentheses (difference {$parenBalance}).";
        }

        $singleQuotes = substr_count($content, "'");
        if ($singleQuotes % 2 !== 0) {
            $errors[] = 'Unclosed single quote (\').';
        }

        $doubleQuotes = substr_count($content, '"');
        if ($doubleQuotes % 2 !== 0) {
            $errors[] = 'Unclosed double quote (").';
        }

        if (! str_contains($content, '$PSScriptRoot')) {
            $errors[] = '$PSScriptRoot not found; the script cannot determine its relative directory.';
        }

        if (! str_contains($content, '$ErrorActionPreference = "Stop"')) {
            $errors[] = '$ErrorActionPreference = "Stop" must be set so install failures are not swallowed.';
        }

        if (! str_contains($content, 'env:init')) {
            $errors[] = 'The artisan env:init call is required to initialize .env.';
        }

        if (! str_contains($content, 'migrate --force')) {
            $errors[] = 'The artisan migrate --force call is required to initialize the database.';
        }

        if (! str_contains($content, 'runner:install')) {
            $errors[] = 'The artisan runner:install call is required to register the drunnerd scheduled task.';
        }

        return $errors;
    }

    /** Validate POSIX shell syntax of install.sh for Linux and macOS releases. */
    public function validatePosixShell(string $content): array
    {
        $errors = [];

        if (trim($content) === '') {
            $errors[] = 'Shell script is empty.';

            return $errors;
        }

        $lines = explode("\n", trim($content));
        $firstLine = trim($lines[0] ?? '');

        if (! str_starts_with($firstLine, '#!/') || ! str_contains($firstLine, 'sh')) {
            $errors[] = "Shebang is invalid: '{$firstLine}' (must start with #!/bin/sh or #!/usr/bin/env bash).";
        }

        if (! str_contains($content, 'set -eu') && ! str_contains($content, 'set -e')) {
            $errors[] = 'Script does not enable safe mode set -e / set -eu.';
        }

        return $errors;
    }

    /** Validate that the Windows .cmd shim uses %~dp0 for relative paths. */
    public function validateCmdShim(string $content): array
    {
        $errors = [];

        if (! str_contains($content, '%~dp0')) {
            $errors[] = 'The .cmd shim must refer to its own directory using %~dp0.';
        }

        return $errors;
    }
}
