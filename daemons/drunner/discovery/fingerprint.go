package discovery

import (
	"drunnerd/schedule"

	"crypto/sha256"
	"encoding/hex"
	"fmt"
	"sort"

	"drunnerd/unit"
)

// Stamp reduces the WHOLE discovery result to one string, so the scanner can answer "has
// anything changed?" without touching a single process.
//
// It is deliberately BROADER than Unit.Fingerprint(). The fingerprint carries only what
// demands a process be restarted (argv, cwd, env); the stamp also carries restart policy,
// health, log rotation, requires, port and socket. The reason: changing health.failures must
// indeed restart nothing, but the change still has to be INSTALLED. A scanner comparing
// fingerprints alone would never call Load for such a change, and the new value would never
// take effect until someone restarted the runner by hand — without a single error.
func Stamp(h Result) string {
	hs := sha256.New()
	// Discover already sorts units by slug, but the stamp must not rely on a caller's
	// promise: a stamp that wobbles with ordering makes every tick look like a change, and
	// the runner reinstalls everything over and over.
	for _, u := range slugOrder(h.Unit) {
		fmt.Fprintf(hs, "slug=%s asal=%s manifest=%s\n", u.Slug, u.Origin, u.PathManifest)
		fmt.Fprintf(hs, "sidik=%s rusak=%s\n", u.Fingerprint(), u.Broken)
		fmt.Fprintf(hs, "kebijakan=%s\n", policyStamp(u))
	}
	return hex.EncodeToString(hs.Sum(nil))[:16]
}

func policyStamp(u unit.Unit) string {
	h := sha256.New()
	fmt.Fprintf(h, "tipe=%s aktif=%t restart=%s\n", u.Kind, u.Aktif, u.Restart)
	fmt.Fprintf(h, "backoff=%v/%v/%v\n", u.Backoff.Min, u.Backoff.Max, u.Backoff.Faktor)
	fmt.Fprintf(h, "crash=%d/%v\n", u.CrashLoop.Restart, u.CrashLoop.Jendela)
	fmt.Fprintf(h, "stop=%d/%v\n", u.SinyalStop, u.TenggatStop)
	fmt.Fprintf(h, "log=%d/%d\n", u.Log.UkuranMaks, u.Log.Simpan)
	fmt.Fprintf(h, "port=%d socket=%s\n", u.Port, u.Socket)
	fmt.Fprintf(h, "build=%q ready=%s\n", u.Build, u.Ready)
	// Requires affects start order, so a change to it has to be visible. The order is
	// meaningful here (it is a list, not a set) and is not sorted.
	fmt.Fprintf(h, "butuh=%q\n", u.Butuh)
	if u.Health == nil {
		fmt.Fprint(h, "sehat=-\n")
	} else {
		s := u.Health
		fmt.Fprintf(h, "sehat=%s %s %s %q %v/%v/%v %s %d\n",
			s.Jenis, s.URL, s.Alamat, s.Perintah,
			s.Interval, s.Tenggat, s.Tenggang, s.OnFailure, s.Ambang)
	}
	fmt.Fprintf(h, "jadwal=%s\n", scheduleStamp(u.Schedule))
	return hex.EncodeToString(h.Sum(nil))[:16]
}

// scheduleStamp uses the schedule's readable form rather than its raw map. Go maps are
// unordered, and %v over one yields a different string between iterations — a stamp carrying
// that would change every tick without anyone editing a thing.
func scheduleStamp(j *schedule.Schedule) string {
	if j == nil {
		return "-"
	}
	return j.String()
}

// slugOrder returns a sorted copy — the stamp must not rely on the caller's promise that
// its input already arrived tidy.
func slugOrder(u []unit.Unit) []unit.Unit {
	out := append([]unit.Unit(nil), u...)
	sort.SliceStable(out, func(i, j int) bool {
		if out[i].Slug != out[j].Slug {
			return out[i].Slug < out[j].Slug
		}
		return out[i].PathManifest < out[j].PathManifest
	})
	return out
}
