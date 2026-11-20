<?php

namespace App\AgentMesh\Policy;

use App\AgentMesh\Contracts\LocalRepoResolver;
use App\Models\Project;
use App\Support\CodeRootRegistry;

/** Matches a remote URL against `.git/config` of the core projects and the registered code roots; reads files only, no git binary. */
class GitRemoteRepoResolver implements LocalRepoResolver
{
    public function __construct(private CodeRootRegistry $roots) {}

    public function localPathFor(string $remote): ?string
    {
        $wanted = self::normalize($remote);
        if ($wanted === '') {
            return null;
        }

        foreach ($this->candidates() as $path) {
            $config = rtrim($path, '/\\').DIRECTORY_SEPARATOR.'.git'.DIRECTORY_SEPARATOR.'config';
            if (! is_file($config)) {
                continue;
            }
            preg_match_all('/^\s*url\s*=\s*(\S+)\s*$/mi', (string) file_get_contents($config), $matches);
            foreach ($matches[1] as $url) {
                if (self::normalize($url) === $wanted) {
                    return $path;
                }
            }
        }

        return null;
    }

    /** @return list<string> */
    private function candidates(): array
    {
        $paths = Project::query()->whereNotNull('path')->pluck('path')->filter(fn ($p) => is_string($p) && $p !== '')->all();

        return array_values(array_unique(array_merge($paths, $this->roots->paths())));
    }

    /** `git@host:org/repo.git`, `ssh://git@host/org/repo`, and `https://host/org/repo/` compare equal. */
    public static function normalize(string $url): string
    {
        $url = trim($url);
        if (preg_match('#^[\w.-]+@([^:/]+):(.+)$#', $url, $m)) {
            $url = $m[1].'/'.$m[2];
        } else {
            $url = preg_replace('#^[a-z+]+://([^@/]+@)?#i', '', $url) ?? $url;
        }
        $url = preg_replace('#(\.git)?/*$#i', '', $url) ?? $url;
        $parts = explode('/', $url, 2);

        return strtolower($parts[0]).(isset($parts[1]) ? '/'.$parts[1] : '');
    }
}
