package discovery

// Decider decides when a discovery result deserves to be installed.
//
// It demands the SAME stamp on two consecutive reads. The reason is concrete: editors,
// `git checkout` and `plugin:install` write manifests non-atomically, and a read that
// catches one half-written yields a "broken" unit. Installed immediately, that stops a
// healthy daemon over a fraction of a second of unfinished file content.
//
// What it does NOT do: treat a broken manifest as a condition to be ignored. A manifest
// that is broken and STAYS broken looks the same on both reads, passes through to Load, and
// its unit is marked broken as it should be. Only conditions that do not persist are
// damped.
type Decider struct {
	terpasang string // the stamp last handed to the caller
	calon     string // the stamp currently awaiting confirmation
}

// Value reports true when this stamp deserves to be installed.
func (p *Decider) Value(cap string) bool {
	if cap == p.terpasang {
		// Nothing changed. A pending candidate is dropped: a file that was briefly broken
		// and then returned to what it was leaves nothing behind.
		p.calon = ""
		return false
	}
	if cap != p.calon {
		p.calon = cap
		return false
	}
	p.terpasang, p.calon = cap, ""
	return true
}

// Install declares which stamp is currently installed without going through the wait —
// used once at boot, when the runner has in fact just loaded that content.
func (p *Decider) Install(cap string) {
	p.terpasang, p.calon = cap, ""
}
