package main

import (
	"flag"
	"fmt"
	"net/http"
	"os"
	"os/exec"
	"strings"

	"drunnerd/discovery"
	"drunnerd/state"
	"drunnerd/supervise"
)

// cmdTakeOver moves one unit from launchd to the runner.
//
// The move happens ONE UNIT AT A TIME and is reversible, not one swap for seven daemons:
// during the transition a unit not yet taken over is still run by its own plist, and
// starting a second copy means two metricsd fighting over port 3030.
func cmdTakeOver(args []string) int {
	fs := flag.NewFlagSet("ambil-alih", flag.ContinueOnError)
	u := commonFlags(fs)
	kering := fs.Bool("dry-run", false, "show what would be done, without doing it")
	if err := fs.Parse(args); err != nil {
		return exitUsage
	}
	if fs.NArg() != 1 {
		return failed("name exactly one unit: drunnerd ambil-alih <unit>")
	}
	slug := fs.Arg(0)

	akar, runtimeDir, err := u.resolve()
	if err != nil {
		return failed("%v", err)
	}

	hasil, err := discovery.Discover(akar)
	if err != nil {
		return failed("%v", err)
	}
	x, ada := hasil.Find(slug)
	if !ada {
		return failed("unit %q not found in any manifest", slug)
	}
	if !x.Valid() {
		return failed("unit %q is broken and cannot be taken over: %s", slug, x.Broken)
	}

	label := supervise.PrefixLabel + slug
	plist := supervise.PlistPath(slug)
	adaPlist := fileExists(plist)

	fmt.Printf("unit    : %s (%s)\n", slug, x.Origin)
	fmt.Printf("program : %s\n", strings.Join(x.Program, " "))
	if adaPlist {
		fmt.Printf("launchd : %s will be booted out, its plist deleted\n", label)
	} else {
		fmt.Printf("launchd : no plist %s — nothing to tear down\n", label)
	}
	if *kering {
		fmt.Println("\n(dry-run — nothing was done)")
		return exitOK
	}

	if adaPlist {
		// bootout is allowed to fail: a job that is genuinely not loaded returns an error,
		// and that is not a failed take-over.
		runLaunchctl("bootout", fmt.Sprintf("gui/%d/%s", os.Getuid(), label))
		if err := os.Remove(plist); err != nil && !os.IsNotExist(err) {
			return failed("delete plist: %v", err)
		}
		fmt.Printf("plist deleted: %s\n", plist)
	}

	store, err := state.Open(runtimeDir)
	if err != nil {
		return failed("%v", err)
	}
	defer store.Close()
	if err := store.SetManaged(slug, true); err != nil {
		return failed("mark as managed: %v", err)
	}

	k, err := clientFrom(u)
	if err != nil {
		fmt.Printf("\nmarked as managed, but the runner cannot be reached (%v).\n"+
			"The unit will start on the next `drunnerd serve`.\n", err)
		return exitOK
	}
	var r supervise.Summary
	if err := k.call(http.MethodPost, "/units/"+slug+"/start", &r); err != nil {
		return failed("runner refused to start it: %v", err)
	}
	fmt.Printf("\n%s is now run by the runner: %s (pid %d)\n", slug, r.Status, r.PID)
	fmt.Printf("to undo: drunnerd kembalikan %s && php artisan daemon:sync --slug=%s\n", slug, slug)
	return exitOK
}

func cmdHandBack(args []string) int {
	fs := flag.NewFlagSet("kembalikan", flag.ContinueOnError)
	u := commonFlags(fs)
	if err := fs.Parse(args); err != nil {
		return exitUsage
	}
	if fs.NArg() != 1 {
		return failed("name exactly one unit: drunnerd kembalikan <unit>")
	}
	slug := fs.Arg(0)

	_, runtimeDir, err := u.resolve()
	if err != nil {
		return failed("%v", err)
	}

	if k, err := clientFrom(u); err == nil {
		var r supervise.Summary
		if err := k.call(http.MethodPost, "/units/"+slug+"/stop", &r); err != nil {
			fmt.Fprintf(os.Stderr, "warning: runner could not stop %s: %v\n", slug, err)
		}
	}

	store, err := state.Open(runtimeDir)
	if err != nil {
		return failed("%v", err)
	}
	defer store.Close()
	if err := store.SetManaged(slug, false); err != nil {
		return failed("%v", err)
	}

	fmt.Printf("%s released from the runner.\n\n"+
		"Its launchd plist is NOT restored — the runner deliberately never writes plists,\n"+
		"so that exactly one party owns that file. Restore it with:\n\n"+
		"    php artisan daemon:sync --slug=%s\n", slug, slug)
	return exitOK
}

func fileExists(p string) bool {
	_, err := os.Stat(p)
	return err == nil
}

func runLaunchctl(args ...string) {
	out, err := exec.Command("launchctl", args...).CombinedOutput()
	if err != nil {
		fmt.Fprintf(os.Stderr, "launchctl %s: %v %s\n", strings.Join(args, " "), err, strings.TrimSpace(string(out)))
	}
}
