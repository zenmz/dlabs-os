package unit

import (
	"os"
	"path/filepath"
	"runtime"
	"strings"
)

// Token mirrors DaemonManager::tokens() in PHP exactly. The values depend on the slug, so
// two units from one manifest (the `daemon` block plus a `daemons[]` entry) get different
// SOURCE and RUNTIME.
//
// {EXE} and {CARGO_OUT} describe the BUILD TARGET. The runner only ever builds for the
// machine it runs on, so here they are always the native values — the cross-compiling
// variants exist on the PHP side alone (App\Support\Daemon\BuildTarget), which is what
// assembles release artefacts for other machines. Both tokens must still be defined here:
// a manifest that uses them has to resolve identically whichever side runs the build, and
// a token left unsubstituted travels into argv verbatim.
func Token(akar, pathManifest, slug string) map[string]string {
	return map[string]string{
		"{ROOT}":      akar,
		"{SOURCE}":    DaemonSource(akar, pathManifest, slug),
		"{RUNTIME}":   filepath.Join(akar, "storage", "daemons", slug),
		"{HOME}":      Home(),
		"{UID}":       uidToken(),
		"{EXE}":       exeToken(),
		"{CARGO_OUT}": "target/release",
	}
}

// BuildToken is the token set for build commands: path tokens become relative to the source
// folder, which is always the build cwd, so a path with spaces cannot split the shell command.
// Counterpart in PHP: DaemonManager::buildTokens().
func BuildToken(tok map[string]string, source string) map[string]string {
	hasil := make(map[string]string, len(tok))
	for k, v := range tok {
		hasil[k] = v
	}
	for _, k := range []string{"{ROOT}", "{SOURCE}", "{RUNTIME}"} {
		if rel, err := filepath.Rel(source, tok[k]); err == nil {
			hasil[k] = rel
		}
	}
	return hasil
}

// exeToken is the executable suffix on THIS machine. Counterpart: BuildTarget::exe().
func exeToken() string {
	if runtime.GOOS == "windows" {
		return ".exe"
	}
	return ""
}

// DaemonSource derives {SOURCE} from WHERE the manifest sits, not from the slug — a
// package's daemon source lives inside the package's own folder.
//
// Counterpart in PHP: DaemonManager::sourceFor(). All three branches must stay identical:
// on a machine without drunnerd it is the plist PHP renders that runs the daemon, and a
// branch that drifts is only felt on the machine nobody is using.
func DaemonSource(akar, pathManifest, slug string) string {
	dir := filepath.Dir(pathManifest)

	switch filepath.Dir(dir) {
	case filepath.Join(akar, "daemons"):
		return dir // core daemon: the manifest's own folder
	case filepath.Join(akar, "plugins"), filepath.Join(akar, "widgets"):
		return filepath.Join(dir, "daemon", slug)
	default:
		return filepath.Join(akar, "daemons", slug) // dropin units.d
	}
}

func Home() string {
	if h := os.Getenv("HOME"); h != "" {
		return h
	}
	h, _ := os.UserHomeDir()
	return h
}

// substitute mimics PHP strtr(): a single pass, NOT recursive (a substitution result is
// never substituted again), and unknown tokens are left exactly as they are.
func substitute(s string, tok map[string]string) string {
	pasangan := make([]string, 0, len(tok)*2)
	for k, v := range tok {
		pasangan = append(pasangan, k, v)
	}
	return strings.NewReplacer(pasangan...).Replace(s)
}

// BuildPath assembles the PATH used to run build commands, mirroring
// DaemonManager::buildPath().
//
// Node is picked by taking the LAST entry of the sorted glob — last ALPHABETICALLY, not the
// highest semver (v9 sorts after v10). That is the PHP behaviour, copied as-is so a build
// here uses the same toolchain as a build through `daemon:sync`; fixing it on one side only
// would leave the two build paths on different node versions.
func BuildPath() string {
	home := Home()
	var bagian []string

	if home != "" {
		if kandidat, _ := filepath.Glob(filepath.Join(home, ".nvm/versions/node/*/bin")); len(kandidat) > 0 {
			bagian = append(bagian, kandidat[len(kandidat)-1])
		}
		if st, err := os.Stat(filepath.Join(home, ".cargo/bin")); err == nil && st.IsDir() {
			bagian = append(bagian, filepath.Join(home, ".cargo/bin"))
		}
	}

	bagian = append(bagian, platformToolchainPath()...)

	if p := os.Getenv("PATH"); p != "" {
		bagian = append(bagian, p)
	} else {
		bagian = append(bagian, fallbackPath())
	}

	// Joining with ":" is fatal on Windows, where a drive letter already contains one.
	return strings.Join(bagian, string(os.PathListSeparator))
}

// RepoRoot derives the repo root from the executable path by walking up until it finds the
// markers that only exist at the root. Used as the default so a runner started by launchd
// does not depend on cwd.
func RepoRoot(mulai string) (string, bool) {
	d := mulai
	for i := 0; i < 12; i++ {
		if hasAll(d, "artisan", "daemons", "composer.json") {
			return d, true
		}
		induk := filepath.Dir(d)
		if induk == d {
			break
		}
		d = induk
	}
	return "", false
}

func hasAll(dir string, nama ...string) bool {
	for _, n := range nama {
		if _, err := os.Stat(filepath.Join(dir, n)); err != nil {
			return false
		}
	}
	return true
}
