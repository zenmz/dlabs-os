package ordering

import (
	"strings"
	"testing"

	"drunnerd/unit"
)

// STATED LIMIT: what is tested is STARTING order, not readiness. Not one test here
// promises a prerequisite is ready to serve by the time its dependant starts — that is the
// health check's job, and the separation is deliberate.

func unitWith(slug string, butuh ...string) unit.Unit {
	return unit.Unit{Slug: slug, Butuh: butuh}
}

func position(urut []string, slug string) int {
	for i, s := range urut {
		if s == slug {
			return i
		}
	}
	return -1
}

func TestPrerequisitesAlwaysComeFirst(t *testing.T) {
	// The slugs are chosen so the correct order is NEITHER alphabetical NOR registration
	// order — a correct result must not be able to arise by coincidence.
	daftar := []unit.Unit{
		unitWith("zebra"),
		unitWith("alfa", "zebra"),
		unitWith("beta", "alfa"),
	}
	urut, hilang, err := Order(daftar)
	if err != nil {
		t.Fatalf("Order: %v", err)
	}
	if len(hilang) != 0 {
		t.Fatalf("ada requires hilang yang tak seharusnya: %v", hilang)
	}
	if position(urut, "zebra") > position(urut, "alfa") || position(urut, "alfa") > position(urut, "beta") {
		t.Fatalf("urutan salah: %v", urut)
	}
}

func TestOrderStableAcrossCalls(t *testing.T) {
	// Go maps are unordered. An Order that follows map iteration starts units in a
	// different sequence on every reload — and the bugs born from that surface only now
	// and then.
	daftar := []unit.Unit{unitWith("a"), unitWith("b"), unitWith("c"), unitWith("d", "a", "b")}
	pertama, _, err := Order(daftar)
	if err != nil {
		t.Fatalf("Order: %v", err)
	}
	for i := 0; i < 30; i++ {
		lagi, _, _ := Order(daftar)
		if strings.Join(lagi, ",") != strings.Join(pertama, ",") {
			t.Fatalf("urutan berubah antar-pemanggilan: %v vs %v", pertama, lagi)
		}
	}
}

func TestCycleRejectedAndItsPathNamed(t *testing.T) {
	// "there is a cycle" without naming its path forces whoever reads it to walk every
	// manifest by hand.
	_, _, err := Order([]unit.Unit{
		unitWith("a", "b"),
		unitWith("b", "c"),
		unitWith("c", "a"),
	})
	if err == nil {
		t.Fatal("lingkaran tidak terdeteksi")
	}
	if !strings.Contains(err.Error(), "->") {
		t.Fatalf("jalur lingkaran tak disebut: %v", err)
	}
	for _, s := range []string{"a", "b", "c"} {
		if !strings.Contains(err.Error(), s) {
			t.Fatalf("anggota lingkaran %q tak disebut: %v", s, err)
		}
	}
}

func TestDependencyOnUnknownUnitReportedNotFatal(t *testing.T) {
	// A package can be uninstalled while another still names it. Failing the whole runner
	// over that means one uninstall takes everything down; staying silent about it means an
	// order that is not guaranteed reads as though it were.
	urut, hilang, err := Order([]unit.Unit{unitWith("a", "hantu"), unitWith("b")})
	if err != nil {
		t.Fatalf("Order failed padahal cuma dependensi hilang: %v", err)
	}
	if len(urut) != 2 {
		t.Fatalf("unit tak semuanya dijadwalkan: %v", urut)
	}
	if got := hilang["a"]; len(got) != 1 || got[0] != "hantu" {
		t.Fatalf("dependensi hilang tak dilaporkan: %v", hilang)
	}
}

func TestReverseActuallyReversesAndLeavesInputAlone(t *testing.T) {
	asal := []string{"a", "b", "c"}
	balik := Reverse(asal)
	if strings.Join(balik, "") != "cba" {
		t.Fatalf("Reverse = %v", balik)
	}
	if strings.Join(asal, "") != "abc" {
		t.Fatalf("Reverse mengubah slice asalnya: %v", asal)
	}
}
