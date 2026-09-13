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

	"drunnerd/discovery"
	"drunnerd/supervise"
	"drunnerd/unit"
)

type client struct {
	alamat string
	token  string
}

func clientFrom(u *common) (*client, error) {
	_, runtimeDir, err := u.resolve()
	if err != nil {
		return nil, err
	}
	b, err := os.ReadFile(filepath.Join(runtimeDir, "token"))
	if err != nil {
		return nil, fmt.Errorf("token tak terbaca (%s) — runner belum pernah dijalankan?", filepath.Join(runtimeDir, "token"))
	}
	return &client{alamat: *u.alamat, token: strings.TrimSpace(string(b))}, nil
}

func (k *client) call(metode, jalur string, keluar any) error {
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
	u := commonFlags(fs)
	sebagaiJSON := fs.Bool("json", false, "keluarkan JSON mentah")
	luring := fs.Bool("luring", false,
		"jangan hubungi runner — laporkan hasil pembacaan manifest saja (argv, cwd, env setelah substitusi token)")
	if err := fs.Parse(args); err != nil {
		return exitUsage
	}

	var balasan struct {
		Unit           []supervise.Summary `json:"unit"`
		RequiresHilang map[string][]string `json:"requires_hilang"`
	}

	var err error
	if *luring {
		// The offline mode exists so the discovery result can be COMPARED against the
		// plists DaemonManager once wrote in PHP, without running a single process.
		// Without that comparison, "the discovery port is faithful" is only a claim.
		return offlineStatus(u, *sebagaiJSON)
	}

	var k *client
	k, err = clientFrom(u)
	if err == nil {
		err = k.call(http.MethodGet, "/units", &balasan)
	}

	if err != nil {
		// The runner is not up. All that can be answered is the discovery result — and
		// that is SAID OUT LOUD. Showing everything as "dead" without naming the reason
		// makes a runner that never started read exactly like seven units that really
		// did die.
		akar, _, e2 := u.resolve()
		if e2 != nil {
			return failed("%v", e2)
		}
		hasil, e3 := discovery.Discover(akar)
		if e3 != nil {
			return failed("%v", e3)
		}
		fmt.Fprintf(os.Stderr, "runner tidak berjalan (%v)\n"+
			"yang di bawah ini hasil pembacaan manifest saja, BUKAN keadaan proses:\n\n", err)
		for _, x := range hasil.Unit {
			st := "?"
			if !x.Valid() {
				st = "broken"
			}
			fmt.Printf("  %-14s %-8s %-9s %s\n", x.Slug, x.Origin, st, summarizeArgv(x.Program))
			if !x.Valid() {
				fmt.Printf("  %-14s          %s\n", "", x.Broken)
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
		if catatan == "" && r.Health != "" && r.Health != "ok" {
			catatan = "health: " + r.Health
		}
		if r.Broken != "" {
			catatan = r.Broken
		}
		if r.Schedule != "" && catatan == "" {
			catatan = summarizeSchedule(r)
		}
		pid := ""
		if r.PID > 0 {
			pid = fmt.Sprint(r.PID)
		}
		up := ""
		if r.SejakDtk > 0 {
			up = (time.Duration(r.SejakDtk) * time.Second).String()
		}
		fmt.Printf("%-14s %-8s %-10s %8s %8s %8d  %s\n", r.Slug, r.Origin, r.Status, pid, up, r.Restart, truncate(catatan, 60))
	}

	if len(balasan.RequiresHilang) > 0 {
		fmt.Println("\nrequires yang menunjuk unit tak dikenal:")
		for slug, daftar := range balasan.RequiresHilang {
			fmt.Printf("  %s -> %s\n", slug, strings.Join(daftar, ", "))
		}
	}
	return exitOK
}

// summarizeSchedule writes one line for a oneshot unit: when it runs next, and what its
// last result was. The last result is included because a scheduled unit that always fails
// looks exactly like one that always succeeds when only its schedule is shown.
func summarizeSchedule(r supervise.Summary) string {
	bagian := []string{r.Schedule}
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

func offlineStatus(u *common, sebagaiJSON bool) int {
	akar, _, err := u.resolve()
	if err != nil {
		return failed("%v", err)
	}
	hasil, err := discovery.Discover(akar)
	if err != nil {
		return failed("%v", err)
	}

	type baris struct {
		Slug        string            `json:"slug"`
		Origin      string            `json:"asal"`
		Manifest    string            `json:"manifest"`
		Program     []string          `json:"program"`
		Cwd         string            `json:"cwd"`
		Env         map[string]string `json:"env"`
		Fingerprint string            `json:"sidik"`
		Kind        string            `json:"tipe"`
		Schedule    string            `json:"jadwal,omitempty"`
		Broken      string            `json:"rusak,omitempty"`
	}
	out := make([]baris, 0, len(hasil.Unit))
	for _, x := range hasil.Unit {
		out = append(out, baris{
			Slug: x.Slug, Origin: string(x.Origin), Manifest: x.PathManifest,
			Program: x.Program, Cwd: x.Cwd, Env: x.Env, Fingerprint: x.Fingerprint(),
			Kind: string(x.Kind), Schedule: scheduleText(x), Broken: x.Broken,
		})
	}

	if sebagaiJSON {
		enc := json.NewEncoder(os.Stdout)
		enc.SetIndent("", "  ")
		_ = enc.Encode(map[string]any{"unit": out})
		return exitOK
	}
	for _, b := range out {
		fmt.Printf("%-14s %-8s %s\n", b.Slug, b.Origin, summarizeArgv(b.Program))
		if b.Broken != "" {
			fmt.Printf("%-14s %-8s RUSAK: %s\n", "", "", b.Broken)
		}
	}
	return exitOK
}

func scheduleText(u unit.Unit) string {
	if u.Schedule == nil {
		return ""
	}
	return u.Schedule.String()
}

// --- history ---

func cmdHistory(args []string) int {
	fs := flag.NewFlagSet("riwayat", flag.ContinueOnError)
	u := commonFlags(fs)
	n := fs.Int("n", 20, "berapa baris terakhir")
	if err := fs.Parse(args); err != nil {
		return exitUsage
	}
	if fs.NArg() != 1 {
		return failed("sebutkan satu unit: drunnerd riwayat <unit>")
	}

	k, err := clientFrom(u)
	if err != nil {
		return failed("%v", err)
	}
	var balasan struct {
		History []supervise.RunSummary `json:"riwayat"`
	}
	if err := k.call(http.MethodGet, fmt.Sprintf("/units/%s/riwayat?n=%d", fs.Arg(0), *n), &balasan); err != nil {
		return failed("%v", err)
	}
	if len(balasan.History) == 0 {
		fmt.Println("belum pernah dijalankan")
		return exitOK
	}

	fmt.Printf("%-20s %10s %6s  %s\n", "MULAI", "DURASI", "KODE", "CATATAN")
	for _, r := range balasan.History {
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

func cmdAction(aksi string, args []string) int {
	fs := flag.NewFlagSet(aksi, flag.ContinueOnError)
	u := commonFlags(fs)
	if err := fs.Parse(args); err != nil {
		return exitUsage
	}
	if fs.NArg() != 1 {
		return failed("sebutkan satu unit: drunnerd %s <unit>", aksi)
	}
	slug := fs.Arg(0)

	k, err := clientFrom(u)
	if err != nil {
		return failed("%v", err)
	}
	var r supervise.Summary
	if err := k.call(http.MethodPost, "/units/"+slug+"/"+aksi, &r); err != nil {
		return failed("%v", err)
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
	u := commonFlags(fs)
	n := fs.Int("n", 200, "berapa baris terakhir")
	if err := fs.Parse(args); err != nil {
		return exitUsage
	}
	if fs.NArg() != 1 {
		return failed("sebutkan satu unit: drunnerd logs <unit>")
	}

	k, err := clientFrom(u)
	if err != nil {
		return failed("%v", err)
	}
	var balasan struct {
		Line []struct {
			Stream string    `json:"aliran"`
			Teks   string    `json:"teks"`
			Waktu  time.Time `json:"time"`
		} `json:"baris"`
	}
	if err := k.call(http.MethodGet, fmt.Sprintf("/units/%s/logs?tail=%d", fs.Arg(0), *n), &balasan); err != nil {
		return failed("%v", err)
	}
	var buf bytes.Buffer
	for _, b := range balasan.Line {
		tanda := " "
		if b.Stream == "err" {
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
	u := commonFlags(fs)
	if err := fs.Parse(args); err != nil {
		return exitUsage
	}
	k, err := clientFrom(u)
	if err != nil {
		return failed("%v", err)
	}
	var balasan struct {
		Unit []supervise.Summary `json:"unit"`
	}
	if err := k.call(http.MethodPost, "/reload", &balasan); err != nil {
		return failed("%v", err)
	}
	fmt.Printf("reload selesai — %d unit\n", len(balasan.Unit))
	return exitOK
}

func summarizeArgv(argv []string) string {
	return truncate(strings.Join(argv, " "), 70)
}

func truncate(s string, n int) string {
	if len(s) <= n {
		return s
	}
	return s[:n-1] + "…"
}
