# Lumaglow

Overglow tarzından ilham alan, **sıfır Electron / sıfır WebView**, saf **Rust (`eframe`/`egui`)** ile yazılmış ultra hafif ve tamamen açık kaynak müzik çalar.

## Özellikler
* **Kapaktan Dinamik Renk Paleti:** Her şarkının renklerine göre yumuşak geçişli ambient arka plan ve glow efektleri.
* **Audio-Reactive Glowing Ring:** Hero kartında ve alt oynatıcı çubuğunda canlı nefes alan halka.
* **4 Player Görünümü:**
  * *Glass Cover* — büyük yuvarlatılmış kapak ve ambient glow
  * *Vinyl Turntable* — dönen plak ve animasyonlu pikap kolu
  * *Ambient Orbs* — yüzen yarı saydam küreler
  * *Lyrics Split* — kelime kelime senkronize **LRCLIB** şarkı sözleri (ücretsiz, API anahtarsız)
* **3 Cinema Mode Stili (Tam Ekran):**
  * *Highlight Block* — saat/tarih, "Playing next", ortada kapak ve büyük blok vurgulu sözler
  * *Chat Bubbles* — sıcak ambient arka plan, sohbet balonu şeklinde şarkı sözleri ve `•••` göstergesi
  * *Minimal Glow* — dikkat dağıtmayan kapak + tek satır söz
* **Kaynak Desteği:**
  * **Lokal dosyalar:** `rodio` + `symphonia` ile doğrudan MP3, FLAC, OGG, WAV, M4A, AAC
  * **Spotify:** OAuth 2.0 / access token ile Web API (Liked Songs, Playlist'ler, Arama)
  * **YouTube Music & SoundCloud:** Güvenli `yt-dlp` subprocess entegrasyonu (arama & akış çözme)

## Windows'ta Derleme

```powershell
cargo build --release
```

Çıkan tek dosya: `target\release\lumaglow.exe`

*(İstersen GitHub'a pushlayıp `.github/workflows/build-windows.yml` ile otomatik `.exe` artifact'i alabilirsin.)*

## YouTube Music & SoundCloud için
Sistemde `yt-dlp` kurulu olması yeterli:

```powershell
winget install yt-dlp.yt-dlp
```

## Linux'ta Ses Olmadan Arayüz Kontrolü (Headless Build)
```bash
cargo check --no-default-features
```
