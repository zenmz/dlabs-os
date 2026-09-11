package temu

// Penentu memutuskan kapan hasil discovery layak dipasang.
//
// Ia menuntut cap yang SAMA pada dua pembacaan berturut-turut. Alasannya konkret:
// editor, `git checkout`, dan `plugin:install` menulis manifest tak-atomik, dan
// pembacaan yang menangkapnya setengah jadi menghasilkan unit "rusak". Dipasang
// seketika, itu menghentikan daemon yang sehat karena sepersekian detik isi
// berkas yang belum selesai ditulis.
//
// Yang TIDAK dilakukannya: menganggap manifest rusak sebagai keadaan yang boleh
// diabaikan. Manifest yang rusak dan DIBIARKAN rusak akan tampil sama pada dua
// pembacaan, lolos ke Muat, dan unitnya ditandai rusak sebagaimana mestinya.
// Yang diredam hanya keadaan yang tak bertahan.
type Penentu struct {
	terpasang string // cap yang terakhir diteruskan ke pemanggil
	calon     string // cap yang sedang menunggu konfirmasi
}

// Nilai mengembalikan true kalau cap ini layak dipasang.
func (p *Penentu) Nilai(cap string) bool {
	if cap == p.terpasang {
		// Tak ada yang berubah. Calon yang menggantung dibatalkan: berkas yang
		// sempat rusak lalu kembali seperti semula tak menyisakan apa pun.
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

// Pasang menyatakan cap mana yang sedang terpasang tanpa melalui penantian —
// dipakai sekali saat boot, ketika runner memang baru saja memuat isinya.
func (p *Penentu) Pasang(cap string) {
	p.terpasang, p.calon = cap, ""
}
