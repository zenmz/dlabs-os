package ordering

import (
	"strings"
	"testing"

	"drunnerd/unit"
)

// BATAS YANG DINYATAKAN: yang diuji urutan MEMULAI, bukan kesiapan. Tak satu
// pun uji di sini menjanjikan pendahulu sudah siap melayani saat penerusnya
// menyala — itu urusan health check, dan sengaja dipisah.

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
	// Slug sengaja dipilih supaya urutan yang benar BUKAN urutan abjad dan
	// BUKAN urutan pendaftaran — hasil yang benar tak boleh bisa lahir dari
	// kebetulan.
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
	// Peta Go tak berurutan. Order yang ikut iterasi peta membuat tiap reload
	// menyalakan unit dalam urutan berbeda — dan bug yang lahir darinya cuma
	// muncul sesekali.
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
	// "ada lingkaran" tanpa jalurnya memaksa yang membacanya menelusuri sendiri
	// seluruh manifest.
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
	// Paket bisa dicopot sementara paket lain masih menyebutnya. Menggagalkan
	// seluruh runner karenanya berarti satu uninstall menjatuhkan segalanya;
	// mendiamkannya berarti urutan yang tak dijamin terbaca seperti dijamin.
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
