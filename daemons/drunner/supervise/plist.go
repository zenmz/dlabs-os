package supervise

import (
	"os"
	"path/filepath"

	"drunnerd/unit"
)

// PrefixLabel adalah prefix label launchd yang dipakai DaemonManager PHP.
const PrefixLabel = "com.dlabs.server-test.daemon."

// LaunchAgentsDir bisa diganti (flag --launch-agents-dir) supaya skrip
// pembuktian bisa menguji kaidah "jangan jalankan yang masih dipegang launchd"
// tanpa menyentuh ~/Library/LaunchAgents mesin ini — di sana ada plist daemon
// yang benar-benar hidup, dan uji yang menyentuhnya bisa mematikannya.
var LaunchAgentsDir = filepath.Join(unit.Home(), "Library/LaunchAgents")

func PlistPath(slug string) string {
	return filepath.Join(LaunchAgentsDir, PrefixLabel+slug+".plist")
}

// PlistExists menjawab pertanyaan yang sebenarnya: apakah ADA PIHAK LAIN yang
// berwenang menjalankan unit ini?
//
// Ia dipakai sebagai gerbang otomatis alih-alih daftar kelola yang diisi
// tangan. Sebabnya: berkas plist ITULAH bahayanya — ia yang dibaca launchd saat
// login dan saat `bootstrap`, dan selama ia ada, menjalankan unit yang sama di
// sini berarti dua proses berebut satu port. Menandainya di daftar terpisah
// menuntut daftar itu tak pernah menyimpang dari keadaan berkas, dan
// penyimpangan seperti itu tak menimbulkan galat apa pun — cuma daemon ganda.
//
// Konsekuensi yang disengaja: gerbang ini MELIKUIDASI DIRINYA SENDIRI. Begitu
// plist terakhir dihapus `ambil-alih`, tak ada lagi yang perlu ditandai, dan
// paket yang dipasang sesudah itu langsung dijalankan begitu manifestnya
// terbaca. Di mesin tanpa launchd (Linux, Docker) ia tak pernah menahan apa pun.
func PlistExists(slug string) bool {
	st, err := os.Stat(PlistPath(slug))
	return err == nil && !st.IsDir()
}
