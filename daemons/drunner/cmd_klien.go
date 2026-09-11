package main

import (
	"bytes"
	"encoding/json"
	"flag"
	"fmt"
	"io"
	"net/http"
	"os"
	"path/filepath"
	"strings"
	"time"

	"drunnerd/awasi"
	"drunnerd/temu"
	"drunnerd/unit"
)

type klien struct {
	alamat string
	token  string
}

func klienDari(u *umum) (*klien, error) {
	_, runtimeDir, err := u.selesaikan()
	if err != nil {
		return nil, err
	}
	b, err := os.ReadFile(filepath.Join(runtimeDir, "token"))
	if err != nil {
		return nil, fmt.Errorf("token tak terbaca (%s) — runner belum pernah dijalankan?", filepath.Join(runtimeDir, "token"))
	}
	return &klien{alamat: *u.alamat, token: strings.TrimSpace(string(b))}, nil
}

func (k *klien) panggil(metode, jalur string, keluar any) error {
	req, err := http.NewRequest(metode, "http://"+k.alamat+jalur, nil)
	if err != nil {
		return err
	}
	req.Header.Set("X-Drunner-Token", k.token)

	c := &http.Client{Timeout: 30 * time.Second}
	resp, err := c.Do(req)
	if err != nil {
		return fmt.Errorf("runner tak menjawab di %s: %w", k.alamat, err)
	}
	defer resp.Body.Close()

	isi, _ := io.ReadAll(resp.Body)
	if resp.StatusCode >= 400 {
		return fmt.Errorf("%s: %s", resp.Status, strings.TrimSpace(string(isi)))
	}
	if keluar == nil {
		return nil
	}
	return json.Unmarshal(isi, keluar)
}

// --- status ---

func cmdStatus(args []string) int {
	fs := flag.NewFlagSet("status", flag.ContinueOnError)
	u := flagUmum(fs)
	sebagaiJSON := fs.Bool("json", false, "keluarkan JSON mentah")
	luring := fs.Bool("luring", false,
		"jangan hubungi runner — laporkan hasil pembacaan manifest saja (argv, cwd, env setelah substitusi token)")
	if err := fs.Parse(args); err != nil {
		return exitUsage
	}

	var balasan struct {
		Unit           []awasi.Ringkas     `json:"unit"`
		RequiresHilang map[string][]string `json:"requires_hilang"`
	}

	var err error
	if *luring {
		// Mode luring ada supaya hasil discovery bisa DIBANDINGKAN dengan plist
		// yang dulu ditulis DaemonManager PHP, tanpa menjalankan satu proses
		// pun. Tanpa pembanding itu, "port discovery-nya setia" cuma klaim.
		return statusLuring(u, *sebagaiJSON)
	}

	var k *klien
	k, err = klienDari(u)
	if err == nil {
		err = k.panggil(http.MethodGet, "/units", &balasan)
	}

	if err != nil {
		// Runner tidak berjalan. Yang bisa dijawab tinggal hasil discovery —
		// dan itu DIKATAKAN. Menampilkan semuanya sebagai "mati" tanpa
		// menyebutkan sebabnya membuat runner yang tak menyala terbaca persis
		// seperti tujuh unit yang benar-benar mati.
		akar, _, e2 := u.selesaikan()
		if e2 != nil {
			return gagal("%v", e2)
		}
		hasil, e3 := temu.Temukan(akar)
		if e3 != nil {
			return gagal("%v", e3)
		}
		fmt.Fprintf(os.Stderr, "runner tidak berjalan (%v)\n"+
			"yang di bawah ini hasil pembacaan manifest saja, BUKAN keadaan proses:\n\n", err)
		for _, x := range hasil.Unit {
			st := "?"
			if !x.Sah() {
				st = "rusak"
			}
			fmt.Printf("  %-14s %-8s %-9s %s\n", x.Slug, x.Asal, st, ringkasArgv(x.Program))
			if !x.Sah() {
				fmt.Printf("  %-14s          %s\n", "", x.Rusak)
			}
		}
		return exitError
	}

	if *sebagaiJSON {
		enc := json.NewEncoder(os.Stdout)
		enc.SetIndent("", "  ")
		_ = enc.Encode(balasan)
		return exitOK
	}

	fmt.Printf("%-14s %-8s %-10s %8s %8s %8s  %s\n", "UNIT", "ASAL", "STATUS", "PID", "UPTIME", "RESTART", "CATATAN")
	for _, r := range balasan.Unit {
		catatan := r.Sebab
		if catatan == "" && r.Sehat != "" && r.Sehat != "ok" {
			catatan = "health: " + r.Sehat
		}
		if r.Rusak != "" {
			catatan = r.Rusak
		}
		if r.Jadwal != "" && catatan == "" {
			catatan = ringkasJadwal(r)
		}
		pid := ""
		if r.PID > 0 {
			pid = fmt.Sprint(r.PID)
		}
		up := ""
		if r.SejakDtk > 0 {
			up = (time.Duration(r.SejakDtk) * time.Second).String()
		}
		fmt.Printf("%-14s %-8s %-10s %8s %8s %8d  %s\n", r.Slug, r.Asal, r.Status, pid, up, r.Restart, potong(catatan, 60))
	}

	if len(balasan.RequiresHilang) > 0 {
		fmt.Println("\nrequires yang menunjuk unit tak dikenal:")
		for slug, daftar := range balasan.RequiresHilang {
			fmt.Printf("  %s -> %s\n", slug, strings.Join(daftar, ", "))
		}
	}
	return exitOK
}

// ringkasJadwal menulis satu baris untuk unit oneshot: kapan berikutnya, dan
// apa hasil terakhirnya. Hasil terakhir ikut karena unit terjadwal yang selalu
// gagal terlihat persis sama dengan yang selalu berhasil kalau yang ditampilkan
// cuma jadwalnya.
func ringkasJadwal(r awasi.Ringkas) string {
	bagian := []string{r.Jadwal}
	if r.BerikutUnix > 0 {
		sisa := time.Until(time.Unix(r.BerikutUnix, 0)).Round(time.Second)
		if sisa < 0 {
			sisa = 0
		}
		bagian = append(bagian, "berikutnya "+sisa.String())
	}
	if h := r.RunTerakhir; h != nil {
		hasil := fmt.Sprintf("terakhir kode %d", h.Kode)
		if h.Sinyal != "" {
			hasil = "terakhir sinyal " + h.Sinyal
		}
		if h.Sebab != "" {
			hasil += " (" + h.Sebab + ")"
		}
		bagian = append(bagian, hasil)
	}
	return strings.Join(bagian, ", ")
}

func statusLuring(u *umum, sebagaiJSON bool) int {
	akar, _, err := u.selesaikan()
	if err != nil {
		return gagal("%v", err)
	}
	hasil, err := temu.Temukan(akar)
	if err != nil {
		return gagal("%v", err)
	}

	type baris struct {
		Slug     string            `json:"slug"`
		Asal     string            `json:"asal"`
		Manifest string            `json:"manifest"`
		Program  []string          `json:"program"`
		Cwd      string            `json:"cwd"`
		Env      map[string]string `json:"env"`
		Sidik    string            `json:"sidik"`
		Tipe     string            `json:"tipe"`
		Jadwal   string            `json:"jadwal,omitempty"`
		Rusak    string            `json:"rusak,omitempty"`
	}
	out := make([]baris, 0, len(hasil.Unit))
	for _, x := range hasil.Unit {
		out = append(out, baris{
			Slug: x.Slug, Asal: string(x.Asal), Manifest: x.PathManifest,
			Program: x.Program, Cwd: x.Cwd, Env: x.Env, Sidik: x.Sidik(),
			Tipe: string(x.Tipe), Jadwal: jadwalTeks(x), Rusak: x.Rusak,
		})
	}

	if sebagaiJSON {
		enc := json.NewEncoder(os.Stdout)
		enc.SetIndent("", "  ")
		_ = enc.Encode(map[string]any{"unit": out})
		return exitOK
	}
	for _, b := range out {
		fmt.Printf("%-14s %-8s %s\n", b.Slug, b.Asal, ringkasArgv(b.Program))
		if b.Rusak != "" {
			fmt.Printf("%-14s %-8s RUSAK: %s\n", "", "", b.Rusak)
		}
	}
	return exitOK
}

func jadwalTeks(u unit.Unit) string {
	if u.Jadwal == nil {
		return ""
	}
	return u.Jadwal.String()
}

// --- riwayat ---

func cmdRiwayat(args []string) int {
	fs := flag.NewFlagSet("riwayat", flag.ContinueOnError)
	u := flagUmum(fs)
	n := fs.Int("n", 20, "berapa baris terakhir")
	if err := fs.Parse(args); err != nil {
		return exitUsage
	}
	if fs.NArg() != 1 {
		return gagal("sebutkan satu unit: drunnerd riwayat <unit>")
	}

	k, err := klienDari(u)
	if err != nil {
		return gagal("%v", err)
	}
	var balasan struct {
		Riwayat []awasi.RunRingkas `json:"riwayat"`
	}
	if err := k.panggil(http.MethodGet, fmt.Sprintf("/units/%s/riwayat?n=%d", fs.Arg(0), *n), &balasan); err != nil {
		return gagal("%v", err)
	}
	if len(balasan.Riwayat) == 0 {
		fmt.Println("belum pernah dijalankan")
		return exitOK
	}

	fmt.Printf("%-20s %10s %6s  %s\n", "MULAI", "DURASI", "KODE", "CATATAN")
	for _, r := range balasan.Riwayat {
		mulai := time.Unix(r.MulaiUnix, 0).Format("2006-01-02 15:04:05")
		durasi, kode := "-", "-"
		if r.SelesaiUnix > 0 {
			durasi = (time.Duration(r.DurasiDtk) * time.Second).String()
		}
		switch {
		case r.Sinyal != "":
			kode = r.Sinyal
		case r.Kode != nil:
			kode = fmt.Sprint(*r.Kode)
		}
		fmt.Printf("%-20s %10s %6s  %s\n", mulai, durasi, kode, r.Sebab)
	}
	return exitOK
}

// --- start / stop / restart / run ---

func cmdAksi(aksi string, args []string) int {
	fs := flag.NewFlagSet(aksi, flag.ContinueOnError)
	u := flagUmum(fs)
	if err := fs.Parse(args); err != nil {
		return exitUsage
	}
	if fs.NArg() != 1 {
		return gagal("sebutkan satu unit: drunnerd %s <unit>", aksi)
	}
	slug := fs.Arg(0)

	k, err := klienDari(u)
	if err != nil {
		return gagal("%v", err)
	}
	var r awasi.Ringkas
	if err := k.panggil(http.MethodPost, "/units/"+slug+"/"+aksi, &r); err != nil {
		return gagal("%v", err)
	}
	fmt.Printf("%s: %s", r.Slug, r.Status)
	if r.PID > 0 {
		fmt.Printf(" (pid %d)", r.PID)
	}
	if r.Sebab != "" {
		fmt.Printf(" — %s", r.Sebab)
	}
	fmt.Println()
	return exitOK
}

// --- logs ---

func cmdLogs(args []string) int {
	fs := flag.NewFlagSet("logs", flag.ContinueOnError)
	u := flagUmum(fs)
	n := fs.Int("n", 200, "berapa baris terakhir")
	if err := fs.Parse(args); err != nil {
		return exitUsage
	}
	if fs.NArg() != 1 {
		return gagal("sebutkan satu unit: drunnerd logs <unit>")
	}

	k, err := klienDari(u)
	if err != nil {
		return gagal("%v", err)
	}
	var balasan struct {
		Baris []struct {
			Aliran string    `json:"aliran"`
			Teks   string    `json:"teks"`
			Waktu  time.Time `json:"waktu"`
		} `json:"baris"`
	}
	if err := k.panggil(http.MethodGet, fmt.Sprintf("/units/%s/logs?tail=%d", fs.Arg(0), *n), &balasan); err != nil {
		return gagal("%v", err)
	}
	var buf bytes.Buffer
	for _, b := range balasan.Baris {
		tanda := " "
		if b.Aliran == "err" {
			tanda = "!"
		}
		fmt.Fprintf(&buf, "%s %s %s\n", b.Waktu.Format("15:04:05"), tanda, b.Teks)
	}
	os.Stdout.Write(buf.Bytes())
	return exitOK
}

// --- reload ---

func cmdReload(args []string) int {
	fs := flag.NewFlagSet("reload", flag.ContinueOnError)
	u := flagUmum(fs)
	if err := fs.Parse(args); err != nil {
		return exitUsage
	}
	k, err := klienDari(u)
	if err != nil {
		return gagal("%v", err)
	}
	var balasan struct {
		Unit []awasi.Ringkas `json:"unit"`
	}
	if err := k.panggil(http.MethodPost, "/reload", &balasan); err != nil {
		return gagal("%v", err)
	}
	fmt.Printf("reload selesai — %d unit\n", len(balasan.Unit))
	return exitOK
}

func ringkasArgv(argv []string) string {
	return potong(strings.Join(argv, " "), 70)
}

func potong(s string, n int) string {
	if len(s) <= n {
		return s
	}
	return s[:n-1] + "…"
}
