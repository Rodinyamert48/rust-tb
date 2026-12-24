# RustTB

Windows 11 görev çubuğu için canlı sahneler. Wallpaper Engine'in masaüstüne yaptığını görev çubuğuna yapar: arkasında animasyon, resim, GIF, video ya da müzik görselleştirmesi oynatır. Cam, simge, saat ve şekil ayarları da vardır.

Tek dosyadır, kurulum gerektirmez. [Releases](https://github.com/Rodinyamert48/rust-tb/releases) sayfasından indirin: çoğu bilgisayar için `RustTB-x64.exe`, ARM işlemciler için `RustTB-arm64.exe`.

## Özellikler

- **Sahneler:** 21 canlı efekt (kutup ışığı, ateş, lav lambası, Matrix, kar, yağmur, yıldızlar…), düz renk, resim, GIF ve video. Üçü müzikle hareket eder.
- **Sahne ayarları:** üç renk, hız, boyut, yoğunluk, opaklık, parlaklık, renk döngüsü, müziğe tepki, fare ışığı.
- **Temalar:** 12 hazır tema, rastgele tema; kendi temanı kaydetme, içe ve dışa aktarma.
- **Cam ve şekil:** saydam, bulanık, akrilik veya opak malzeme; yan/üst/alt boşluk, yuvarlak köşe, akan kenarlık.
- **Simgeler:** boyut, aralık, opaklık, düğme zemini ve köşesi, çalışan uygulama göstergesinin rengi ve boyutu.
- **Saat ve tepsi:** yazı rengi, boyutu, tipi; tarih, tepsi simgeleri, ağ/ses/pil ve saati gizleme.
- **Davranış:** pencere ekranı kaplayınca ya da pildeyken duraklat, gizle veya Windows görünümüne dön. Tam ekranda sahne her zaman durur.
- **Windows ayarları:** hizalama, arama, düğme birleştirme, görev görünümü, pencere öğeleri, saniye, otomatik gizleme, başlangıçta çalıştırma.

Bir ayara sağ tıklamak onu varsayılana döndürür.

## Nasıl çalışır

Görev çubuğunun opak zemini, Windows'un XAML tanılama arayüzüyle Explorer'a yüklenen küçük bir DLL ile saydamlaştırılır. Sahne, görev çubuğunun hemen arkasında duran ve tıklamaları geçiren bir pencereye çizilir. Sistem dosyaları değişmez. Uygulama kapanınca, çökse bile, görev çubuğu eski hâline döner.

Explorer'a DLL yüklediği ve imzasız olduğu için SmartScreen ya da antivirüs uyarı verebilir.

## Sınırlar

- Yalnızca Windows 11. Büyük Windows güncellemeleri görev çubuğunun iç yapısını değiştirirse bazı ayarlar çalışmayabilir; ayarlar penceresinin sol altında kaç ayarın uygulandığı yazar.
- “Bulanık” ve “Akrilik” malzeme, Windows'un saydamlık efektleri kapalıyken düz yarı saydam renge döner.
- Görev çubuğunun yüksekliği değiştirilemez.
- Video, Media Foundation gerektirir (Windows "N" sürümlerinde Media Feature Pack).

## Komut satırı

Uygulama çalışırken aynı exe komut iletir:

```
RustTB.exe --settings 2            ayarları belirli sayfada aç (0-5)
RustTB.exe --preset 4              hazır temayı uygula
RustTB.exe --set speed=80          tek ayarı değiştir
RustTB.exe --load tema.rusttb      tüm ayarları dosyadan yükle
RustTB.exe --status durum.txt      durumu dosyaya yaz
RustTB.exe --exit                  kapat
```

## Derleme

Windows'ta `./build.ps1`; Linux'tan çapraz derleme için `./build.sh`.

| Klasör | İçerik |
|---|---|
| `engine` | Sahne motoru: efektler, GIF çözücü, spektrum, ayarlar, XAML kuralları. Windows'a bağımlı değildir. |
| `app` | Uygulama: çizim iş parçacığı, medya, ses, ayarlar penceresi. |
| `xaml` | Explorer'a yüklenen DLL. |
| `ci` | Gerçek Windows'ta uçtan uca testler; her push'ta x64 ve ARM64 üzerinde çalışır. |

Tüm efektleri görmek için: `cargo run --release -p rusttb-engine --example sheet > efektler.ppm`
