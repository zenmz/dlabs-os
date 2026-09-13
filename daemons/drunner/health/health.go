// Package sehat menjalankan pemeriksaan kesehatan unit.
//
// KENAPA ADA. launchd hanya tahu satu hal: proses mati atau tidak. Daemon yang
// HIDUP tapi berhenti menjawab — deadlock, pool koneksi habis, goroutine
// penerima mati — terlihat persis seperti daemon yang sehat. Enam manifest di
// repo ini sudah menuliskan field `health` sejak lama, dan sampai sekarang tak
// ada satu baris pun yang membacanya.
//
// BATAS YANG DINYATAKAN: pemeriksaan di sini membuktikan endpoint-nya menjawab,
// bukan bahwa unitnya mengerjakan pekerjaannya dengan benar.
package health

import (
	"context"
	"fmt"
	"net"
	"net/http"
	"os/exec"

	"drunnerd/unit"
)

// Probe memakai koneksi sekali pakai, bukan http.DefaultClient.
//
// Client bawaan menyimpan koneksi idle di pool. Sesudah mesin bangun tidur,
// koneksi di pool itu sudah mati di sisi kernel tapi belum diketahui Go —
// request berikutnya menghabiskan SELURUH tenggat di koneksi bangkai, dan
// hasilnya "context deadline exceeded" atas endpoint yang sebenarnya menjawab
// dalam sepersekian milidetik. Proxy dinolkan supaya probe ke 127.0.0.1 tak
// tunduk pada HTTP_PROXY yang kebetulan ada di environment runner.
//
// BATAS: perbaikan ini masuk atas penalaran, bukan pembuktian — memerahkannya
// menuntut mesin benar-benar tidur, dan tak ada skrip di sini yang bisa.
var client = &http.Client{Transport: &http.Transport{DisableKeepAlives: true, Proxy: nil}}

// Check mengembalikan nil kalau unit sehat.
func Check(ctx context.Context, s *unit.Health) error {
	if s == nil {
		return nil
	}
	ctx, batal := context.WithTimeout(ctx, s.Tenggat)
	defer batal()

	switch s.Jenis {
	case unit.SehatHTTP:
		req, err := http.NewRequestWithContext(ctx, http.MethodGet, s.URL, nil)
		if err != nil {
			return err
		}
		resp, err := client.Do(req)
		if err != nil {
			return err
		}
		defer resp.Body.Close()
		if resp.StatusCode < 200 || resp.StatusCode >= 400 {
			return fmt.Errorf("status %d", resp.StatusCode)
		}
		return nil

	case unit.SehatTCP:
		var d net.Dialer
		c, err := d.DialContext(ctx, "tcp", s.Alamat)
		if err != nil {
			return err
		}
		return c.Close()

	case unit.SehatUnix:
		var d net.Dialer
		c, err := d.DialContext(ctx, "unix", s.Alamat)
		if err != nil {
			return err
		}
		return c.Close()

	case unit.SehatExec:
		cmd := exec.CommandContext(ctx, s.Perintah[0], s.Perintah[1:]...)
		if out, err := cmd.CombinedOutput(); err != nil {
			return fmt.Errorf("%v: %s", err, summarize(string(out)))
		}
		return nil
	}
	return fmt.Errorf("jenis health %q tak dikenal", s.Jenis)
}

func summarize(s string) string {
	if len(s) > 200 {
		return s[:200] + "…"
	}
	return s
}
