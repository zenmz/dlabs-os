package supervise

import "testing"

// Status values are a WIRE CONTRACT, not internal labels: they are what appears in
// `GET /units`, in `drunnerd status`, and in the documents that name them. Changing one
// raises no error at all — the reader on the other side simply stops recognising the status,
// and a healthy unit reads as a state nobody knows.
//
// This defect class has already happened once in this repo: a bulk identifier rename also
// rewrote the contents of string literals, and two of the nine values below changed on their
// own without anyone asking. The expectations are written out LITERALLY rather than derived
// from the constants — a list that copies the constants would change along with them and
// could never go red.
func TestStatusValuesAreAWireContract(t *testing.T) {
	want := map[Status]string{
		Mati:      "dead",
		Build:     "starting",
		Running:   "running",
		Berhenti:  "stopping",
		CrashLoop: "crashloop",
		Diamati:   "observed",
		Broken:    "broken",
		Disabled:  "disabled",
		Terjadwal: "scheduled",
	}

	for got, expected := range want {
		if string(got) != expected {
			t.Errorf("status value = %q, want %q — the wire contract changed unasked", string(got), expected)
		}
	}

	// And no two statuses may share a value: both would read as one state on the receiving
	// side, and the one that loses could never be reported at all.
	seen := map[string]bool{}
	for s := range want {
		if seen[string(s)] {
			t.Errorf("status value %q is used twice", string(s))
		}
		seen[string(s)] = true
	}
}
