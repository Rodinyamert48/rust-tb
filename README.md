# RustTB

Windows 10 / 11 için **Rust ile yazılmış**, çok düşük RAM kullanan şeffaf görev çubuğu uygulaması.
TranslucentTB benzeri efektler + Windhawk tarzı görev çubuğu özelleştirmeleri, tek bir `.exe` içinde.

![simge](app/res/rusttb.ico)

## Özellikler

**Görünüm (her monitördeki görev çubuğu için ayrı ayrı)**

| Durum | Ne zaman |
|---|---|
| Masaüstü | Varsayılan durum |
| Pencere açık | Monitörde simge durumuna küçültülmemiş bir pencere varsa |
| Tam ekran pencere | Monitörde ekranı kaplamış (maksimize) bir pencere varsa |
| Başlat / Arama | Başlat menüsü veya Arama açıkken |

Her durum için efekt: **Normal (Windows)**, **Opak**, **Şeffaf**, **Bulanık**, **Akrilik**,
renk seçici ve opaklık kaydırıcısı. Değişiklikler anında uygulanır.

**Windows 11**
- XAML arka planını şeffaf yapma (22H2 ve sonrasında efektin görünmesi için gerekli)
- Görev çubuğunun üst kenar çizgisini gizleme

**Görev çubuğu özelleştirme (Windhawk benzeri)**
- Hizalama: sol / orta
- Arama: gizli / yalnızca simge / arama kutusu / simge ve etiket
- Düğme birleştirme: her zaman / dolunca / asla
- Görev görünümü düğmesi, Pencere öğeleri (Widgets), otomatik gizleme
- Saatte saniye gösterme, "Masaüstünü göster" köşesi
- Windows ile başlat
- Tek tıkla Explorer'ı yeniden başlatma

## Düşük RAM nasıl sağlanıyor?

- Arayüz çatısı yok: saf Win32 API (`windows-sys`), yerel kontroller.
- Arka planda yalnızca gizli bir pencere, bir tepsi simgesi ve bir zamanlayıcı çalışır.
- Pencere taraması yalnızca bir pencere olayı geldiğinde yapılır (WinEvent kancaları sadece bir bayrak kurar).
- Ayarlar penceresi kapatıldığında tamamen yok edilir ve çalışma kümesi boşaltılır
  (`SetProcessWorkingSetSize`). Ayarlar penceresinin sağ üstünde anlık RAM kullanımı görünür.
- Release derlemesi: `opt-level = "z"`, LTO, `panic = "abort"`, sembol temizleme.

## Kullanım

1. [Actions](../../actions) sekmesinden son başarılı derlemenin `RustTB-x64` (veya ARM cihazlar için `RustTB-arm64`)
   artefaktını indirin ya da aşağıdaki gibi kendiniz derleyin.
2. `RustTB.exe`'yi çalıştırın. İlk açılışta ayarlar penceresi gelir.
3. Sonrasında uygulama bildirim alanında (saatin yanında) çalışır:
   - **Sol tık**: Ayarlar
   - **Sağ tık**: Etkin / devre dışı, Explorer'ı yeniden başlat, Çıkış

Ayarlar `%APPDATA%\RustTB\config.ini` dosyasında tutulur. Çıkışta görev çubuğu Windows'un kendi görünümüne döner.

## Derleme

Gereksinim: [Rust](https://rustup.rs) (stable) ve Windows'ta Visual Studio Build Tools (C++).

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1
```

Sonuç: `dist\RustTB.exe` (XAML köprüsü DLL'i exe'nin içine gömülüdür).

Linux'tan çapraz derleme:

```bash
sudo apt install gcc-mingw-w64-x86-64
```

```bash
rustup target add x86_64-pc-windows-gnu
```

```bash
./build.sh
```

`RUSTTB_XAML_DLL` ortam değişkeni verilmeden derlenirse DLL gömülmez; bu durumda
`rusttb_xaml.dll` dosyası exe ile aynı klasörde olmalıdır.

## Proje yapısı

```
app/            RustTB.exe
  src/main.rs     tepsi simgesi, zamanlayıcı, pencere olayları, uygulama durumu
  src/taskbar.rs  SetWindowCompositionAttribute efektleri, maksimize/Başlat tespiti
  src/ui.rs       ayarlar penceresi (Win32, DPI uyumlu)
  src/tweaks.rs   kayıt defteri tabanlı görev çubuğu ayarları
  src/xaml.rs     Windows 11 XAML köprüsünü Explorer'a yükleme
  src/config.rs   ayar dosyası
xaml/           rusttb_xaml.dll (Explorer içine yüklenen XAML köprüsü)
```

### Windows 11 XAML köprüsü nasıl çalışır?

Windows 11 22H2+ görev çubuğunun arka planı XAML ile çizilir ve klasik bileşim efektlerini örter.
RustTB, Microsoft'un XAML tanılama API'si (`InitializeXamlDiagnosticsEx`) ile küçük bir DLL'i
Explorer'a yükler. DLL görsel ağaçta `Taskbar.TaskbarBackground` altındaki
`BackgroundFill` / `BackgroundStroke` dikdörtgenlerini bulur ve dolgularını şeffaf yapar
(TranslucentTB ve Windhawk da aynı yöntemi kullanır). Çıkışta değişiklikler geri alınır.

## Bilinen sınırlamalar

- Explorer'a DLL yükleme bazı antivirüs yazılımları tarafından şüpheli bulunabilir.
- Windows'un yeni sürümlerinde "Pencere öğeleri" ayarı Windows tarafından korunur; bu durumda
  RustTB uyarı verir ve ayarın Windows Ayarlar'dan değiştirilmesini önerir.
- Bazı görev çubuğu ayarları için Explorer'ı yeniden başlatmak gerekebilir.
- Farklı monitörlerde farklı durumlar olduğunda Windows 11 XAML arka planı tüm görev çubukları
  için birlikte şeffaf yapılır.
