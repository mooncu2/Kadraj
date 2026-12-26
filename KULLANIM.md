# Kadraj • Tapo C211

Windows x64 için yerel RTSP görüntüleyici ve sanal kamera. Kadraj.exe’yi klasöründeki DLL ve iki ONNX modeliyle birlikte tut. FFmpeg ve OBS Studio 33.0.3 ile denendi. Sanal kamera için OBS Studio kurulu olmalı. Başka bilgisayarda FFmpeg'i PATH'e ekle veya ffmpeg.exe dosyasını Kadraj.exe yanına koy. OBS Studio'yu Windows yükleyicisiyle kur.

## İlk açılış ve kurulum sihirbazı

Kadraj ilk kez açıldığında (kayıtlı hesap yokken) **5 adımlı kurulum sihirbazı** ile başlar. Kurulumu zaten yaptıysan sağ üstteki **Kurulumu atla** bağlantısıyla doğrudan giriş ekranına geçebilir, sonradan bağlantı ekranındaki **Kurulum rehberi** veya **Yardım** penceresinden sihirbazı yeniden açabilirsin.

1. **Kamera & Tapo:** Tapo C211'i kutusundan çıkarıp prize tak, telefonundaki Tapo uygulamasıyla 2,4 GHz Wi-Fi ağına bağla. İlk kurulum için internet gerekebilir. PC aynı yerel ağda olmalı (mümkünse modeme Ethernet ile bağla).
2. **Hesap & Erişim:** Tapo'da **Kamera ayarları > Gelişmiş ayarlar > Kamera hesabı** bölümünde yerel bir kullanıcı adı ve parola oluştur. Uygulamada **Me > Third-Party Services > Third-Party Compatibility** ayarını aç (eski sürümlerde Tapo Lab altındadır). İsteğe bağlı internet kısıtlaması için **Cihaz Bilgileri** ekranından kameranın MAC adresini not alabilirsin.
3. **Sabit IP & Gizlilik:** Tapo uygulamasında **Cihaz Ayarları > Gelişmiş Ayarlar > Ağ Ayarları** bölümünden **Statik IP** seçeneğini aç, ekrandaki IP adresini not al ve sağ üstten **Kaydet**'e bas. Kamerayı yalnızca yerel ağdan kullanmak istiyorsan (isteğe bağlı) modem arayüzünde MAC adresinin yalnızca **internet (WAN)** erişimini engelle, **LAN** erişimini açık bırak ve port yönlendirme açma.
4. **Sanal Kamera:** Görüşme uygulamalarında webcam olarak kullanmak için **OBS Virtual Camera** sürücüsü otomatik kontrol edilir; OBS kurulu ancak sürücü eksikse tek tıkla onarılabilir. Bu adım isteğe bağlıdır.
5. **Bağlan:** Sabit IP adresini, yerel kamera hesabını ve (isteğe bağlı olarak gece modu / aç-kapa için) TP-Link hesap şifreni girip **Bağlan ve Başla** düğmesine bas. **Yüksek** kalite `/stream1`, **Düşük** kalite `/stream2` kullanır.

## Önce kamerasız dene

1. OBS kapalıyken **Kamerasız dene** seçeneğine bas. Renkli hareketli deseni görmelisin.
2. **Sanal kamerayı başlat** düğmesine bas. Discord’da Kullanıcı Ayarları > Ses ve Görüntü > Kamera bölümünde **OBS Virtual Camera** seç. Escom’da kamera seçicisini kullan. Tarayıcı kamera izni isteyebilir. Bazı hizmetler sanal kamera kullanımını kısıtlayabilir.
3. Önizleme ve çıkış aynı kadrajı gösterir. Mikrofonu görüşme uygulamasından ayrıca seç. **Denemeyi bitir** test görüntüsünü ve sanal çıkışı durdurur.

## Bağlantı ve motor kullanımı

1. İlk görüntü gelince hesap şifreli olarak kaydedilir ve Kadraj sonraki açılışlarda kendiliğinden bağlanır. Görüntü geldikten sonra yön düğmelerini birer kez dene. Kısa basış küçük bir adım atar, basılı tutarsan bırakana kadar döner. Adımın boyunu **Ayarlar > Gelişmiş > Hareket süresi** ile değiştir. Cihaz yazılımına göre ONVIF hareket desteği değişebilir. Kamera yanıt vermeden bağlantıyı kapatırsa Kadraj komutu kendisi yeniden gönderir. Komut kabul edilmezse kameranın yanıtı ekranda yazar. Motor yanıtları Kadraj.exe yanındaki `motor-kayit.txt` dosyasına kaydedilir, dosyada kullanıcı adı ve parola yoktur. Motor tepki vermiyorsa TCP 2020 erişimini ve kamera hesabını kontrol et. Kadraj ONVIF girişinde kameranın kendi saatini kullanır, bu yüzden kamera saatinin kayması sorun olmamalıdır. Video için TCP 554 gerekir. Modemde port yönlendirmesi açma.
2. **Kişi**, **Yüz** veya (TP-Link şifresi giriliyse) **Kamera takibi (%0 CPU)** seç. **Kamera takibi** Tapo C211'in kendi çipindeki takibi kullanır ve bilgisayar işlemcisini tüketmez; açıldığında Kadraj'ın PC takibi otomatik kapanır. **Kişi** veya **Yüz** seçildiğinde birden çok hedef varsa önce merkeze ve güven puanına, sonra bir önceki konuma öncelik verilir. Kimlik tanıma yapılmaz. Kamera kendi kendine de takip ediyorsa Tapo'daki takibi kapat. Motorla takibi kapattığında dijital takip için 1× üzerinde yakınlaştır. Yön tuşu otomatik takibi kapatır. Tek bir başarısız komut takibi kapatmaz. Kameranın açısı okunamazsa Kadraj adımlı takibe geçer, bunu Takip bölümünde yazar ve 15 saniyede bir yeniden dener. Motorla takipte Kadraj kameranın açısını okur, senin odadaki yönünü ve hızını hesaplar. Kameraya hız yerine gideceği açı gönderilir. Kalkış ve duruşu kameranın kendisi yapar, motor sabit hızla döner ve seni geçmez. Yön tuşları da böyle çalışır. **Hızlı takip** daha sık bakar ve daha erken döner, motorun en yüksek hızını artırmaz. Sen ortadayken kamera durur, küçük hareketlerde dönmez. Görüntüden çıkarsan gittiğin yöne doğru yaklaşık 80, sonra 160 derece arar. Bulamazsa 8 saniye sonra seni son gördüğü yere döner ve bekler. Ortadayken kaybolursan 2,5 saniye bekler, sonra bir kez iki yana bakar. Ekran ve afişlerdeki küçük insan resimleri yeni hedef sayılmaz. Hızlı koşan birini motor yakalayamayabilir. Dur, sonraki adımları iptal eder. Başlamış hareket kısa adım sonunda durur.
3. Sanal çıkışı başlat ve görüşme uygulamasından seç. OBS’de aynı anda sanal kamera yayını başlatma. Kadraj açık kalmalı.

Yakınlaştırılmış takipte Kadraj art arda gelen karelerin ne kadar kaydığını ölçer ve kadrajı aynı karede kaydırır. Böylece kamera dönerken görüntü titremez. Karanlıkta veya düz bir duvarda karşılaştıracak ayrıntı olmadığı için kameranın bildirdiği açı kullanılır ve sonuç daha kaba olur.

## Pencere

Sağda üç sekme var: **Kamera** sekmesinde yön, takip, konumlar, gece modu ve kamerayı kapatma; **Katman** sekmesinde kamera üstüne istediğin kadar yazı ve fotoğraf/logo ekleme (önizleme, sanal kamera, fotoğraf ve video kaydına yansır); geri kalan her şey **Ayarlar** sekmesindedir. Önizlemenin üst çubuğundaki `− / %100 / +` düğmeleriyle önizleme boyutunu küçültüp büyütebilir, **Önizlemeyi kapat** düğmesiyle (veya kısayolla) tek tıkla kapatabilirsin. Pencere büyütüldüğünde alttaki zoom ve preset çubukları ekrandan taşmaz. Hesabı veya IP adresini değiştirmek için **Ayarlar > Hesap** bölümünü kullan.

**Katman** sekmesinde **+ Yazı ekle** ve **+ Ekle** düğmeleri her basışta yeni bir katman ekler. Fotoğraf seçerken birden fazla dosya işaretleyebilir ya da dosyaları pencereye birlikte sürükleyebilirsin. Listede bir katmanın adına tıklayınca ayarları açılır, **Sil** onu kaldırır. **Yatay aynala** sağ ile solu, **Dikey aynala** üst ile altı değiştirir. Aynısını önizlemede de yapabilirsin: katmanı köşesinden tut ve karşı kenarın ötesine çek. Yana çekersen yatay, yukarı veya aşağı çekersen dikey aynalanır.

## Saatin yanındaki simge

Pencereyi çarpıdan kapatınca Kadraj saatin yanında çalışmaya devam eder. Kamera bağlantısı, takip, kayıt ve sanal kamera sürer. Simgeye tıklayınca pencere geri gelir. Sağ tıklayınca konumlar, presetler, gece modu, kamerayı kapatma ve **Bağlantıyı kes ve çık** görünür. Windows yeni simgeleri önce **^** okunun altında saklar, oradan görev çubuğuna sürükleyebilirsin. Kadraj açıkken yeniden başlatırsan ikinci bir kopya açılmaz, açık olan pencere öne gelir.

## Konumlar

Kamerayı istediğin yöne çevir, **Konumlar > Düzenle** ile ad yaz ve **Kaydet** düğmesine bas. Konumun adına basınca kamera oraya döner. Düzenle bölümünde her konum için iki görev seçebilirsin:

- **Başlangıç:** Kadraj bağlanınca kamera buraya döner. Bağlanırken bir yön tuşuna basarsan veya takibi açarsan dönmez. Yayın kopup kendiliğinden geri gelirse de dönmez.
- **Bekleme:** Kamera kapatılmadan önce buraya döner. İstersen 1, 5 veya 15 dakika kullanılmayınca da döner. Takip açıkken süre, kişi görünmediği sürece sayılır.

## Açılış ve kapanış

**Ayarlar > Açılış ve kapanış** bölümünde birbirinden bağımsız iki seçenek vardır, ikisi de başta açıktır.

- **Açılışta kamerayı aç ve dön:** Kadraj bağlanırken kamera kapalıysa önce onu açar, görüntü gelince başlangıç konumuna döner. Bu seçenek kapalıyken kapalı kameraya da bağlanılır, kamera ancak sen **Kamerayı aç** deyince açılır.
- **Çıkışta dön ve kamerayı kapat:** **Bağlantıyı kes ve çık** deyince pencere kapanır. Kamera bekleme konumuna döner, vardıktan sonra kapanır, en son Kadraj tamamen kapanır. Bunu simgenin üzerinde izleyebilirsin. Kamera kapatılamazsa pencere geri gelir ve bunu yazar.

**Kamerayı kapat** düğmesi de önce bekleme konumuna döner, ama bağlantıyı kesmez. Kamerayı açıp kapatmak için TP-Link şifresinin girilmiş olması gerekir. Kapalı kamera telefondaki Tapo uygulamasında da görüntü vermez.

## Kamera ayarları

**Ayarlar > Görüntü ve renk** bölümünde **Tarih ve saat yazısı** kapalıyken Kadraj, kameranın görüntüye yazdığı tarihi bağlanınca siler. **Tapo yazısı** kapalıyken köşedeki logo önizleme, sanal kamera, fotoğraf ve kayıttan çıkarılır. Logonun altı çevresindeki görüntüyle doldurulur, kameranın kendisinde logo açık kalır. Gece modu ve kamerayı kapatma için Tapo uygulamasına girdiğin TP-Link hesabının şifresi gerekir, çünkü C211 bunları ONVIF ile sunmaz. Bu, kamera hesabının şifresi değildir. Google veya Apple ile giriyorsan önce Tapo uygulamasında bir şifre belirle. Şifre ağa gönderilmez ve `hesap.dat` içinde şifreli tutulur. Yanlış şifre yeniden denenmez, çünkü kamera girişi bir süre kilitleyebilir.

## Bağlantı koparsa

Görüntü bir kez geldikten sonra bağlantı kesilirse Kadraj kendisi yeniden bağlanır. Denemeler arasında 1 ile 5 saniye bekler ve sen **Bağlantıyı kes ve çık** diyene kadar sürdürür. Bu sırada önizleme, sanal kamera ve kayıt son kareyi gösterir. Karşı taraf donmuş görüntü görür. İlk bağlantı hiç kurulamazsa veya kamera hesabı reddedilirse deneme durur ve nedeni yazılır. Otomatik giriş her açılışta yalnızca bir kez denenir, çünkü yanlış parolayı tekrarlamak kamera hesabını kilitleyebilir.

## Kısayollar

Kısayollar ekranında bir eylemin yanındaki kutuya tıkla ve istediğin tuşa ya da tuş birleşimine bas. Örneğin 2× için Shift + F7, 5× için F8 seçebilirsin. × atamayı siler, Esc iptal eder. Ayarlar otomatik kaydedilir. Windows’un ayırdığı kombinasyonlar çalışmayabilir.

Bağlantı sırasında kısayollar diğer uygulamalarda da çalışır. Yazarken yanlışlıkla kamerayı oynatmamak için tek harf yerine işlev tuşlarını tercih edebilirsin. Yardım ve kısayol pencereleri açıkken atamalar duraklatılır.

| İşlem | Varsayılan |
|---|---|
| Yön | Ctrl + Alt + ok tuşları |
| Yakınlaştır / uzaklaştır | Ctrl + Alt + Page Up / Page Down |
| 1× görünüm | Ctrl + Alt + Home |
| 2×, 5× ve 10× | İlk açılışta boş |

## Yumuşak zoom

Önizlemenin altından 1×, 2×, 5× veya 10× seç. Kaydırıcı ara değerleri, + ve − düğmeleri 0,25× adımları ayarlar. Yeşil sayı geçiş sırasında gerçek büyütmeyi gösterir. Aynı geçiş sanal kameraya da uygulanır. Ana akış 16:9 ve en fazla 2560 × 1440 ise kendi çözünürlüğünde işlenir ve önce kırpılır. 2304 × 1296 bir akışta yaklaşık 1,8× büyütmeye kadar ayrıntı kaybı olmaz. Daha yüksek seviyelerde, özellikle 10×’te ayrıntı azalır.

Sağdaki **Zoom hızı** kaydırıcısıyla geçişleri 0,25× ile 3× arasında ayarla. 1× düğmesi standart hıza döner. Hız tercihi kaydedilir.

Yakınlaştırdıktan sonra önizlemeyi sol fare tuşuyla sürükle. Bu hareket otomatik takibi kapatır ve yalnızca dijital kadrajı değiştirir. Önizlemeye çift tıklamak aynı büyütmede kadrajı ortalar. 1× büyütmeye döndüğünde tüm görüntü görünür.

## CPU ölçümü

Bu bilgisayarda 16 mantıksal işlemci üzerinden her koşul için 15 saniyelik birer ölçüm alındı. Kadraj ve ona bağlı FFmpeg'in işlemci süreleri toplam kapasiteye oranlandı. Hareketli test deseni 1280 × 720, 20 fps, sabit 5× zoom ve takip kapalıyken kullanıldı. OBS satırında sanal çıkış açık, görüşme uygulaması bağlı değildi.

| Durum | Önce | Sonra |
|---|---:|---:|
| Önizleme | %2,58 | %1,33 |
| Önizleme ve OBS | %3,17 | %1,27 |

Tablo, ana akış 1280 × 720’ye küçültülürken alındı. Kendi çözünürlüğünde işleme daha fazla işlemci ve bellek kullanır, yeni sürüm bu bilgisayarda henüz ölçülmedi. Yük fazla gelirse **Düşük** görüntü kalitesini seç.

Kısa ölçümlerde zamanlama farkları olabilir. Bunlar gerçek RTSP akışı, görüşme veya yapay zekâ takibi için bir üst sınır değildir. Yeni sürüm desteklenen sistemlerde önizlemeyi GPU ile çizer. Sanal kameraya NV12 görüntü verir.

## Yerel ağ ve gecikme

Kadraj yalnızca özel IPv4 adreslerini kabul eder. Video TCP üzerinden H.264 olarak gelir. Önizlemenin üstünde işlenen çözünürlük yazar. Sanal kamera, fotoğraf ve kayıt 1280 × 720’dir. Sanal sürücü 30 fps bildirir, benzersiz kare sayısı kameraya bağlıdır. Önizlemedeki fps değeri alınan kareleri sayar. RTSP, Wi-Fi ve kod çözme gecikme ekler. Takılma varsa düşük bant seçeneğini dene.

Kamera hesabı Kadraj.exe yanındaki `hesap.dat` dosyasında (Microsoft Store / MSIX kurulumunda `%LOCALAPPDATA%\Kadraj` altında), Windows (DPAPI) ile şifreli tutulur. Dosyayı yalnızca bu bilgisayardaki Windows hesabın açabilir. Bağlantı ekranındaki **Kayıtlı hesabı sil** düğmesi onu siler. Parola FFmpeg komut satırına yazılmaz. IP, akış seçimi, katmanlar ve kısayollar `ayarlar.json` içinde tutulur. Görüntü yalnızca sen **Fotoğraf** veya **Video kaydı** seçince `Medya` klasörüne kaydedilir. Videolar 1280 × 720, 20 fps, sessiz MKV dosyasıdır. RTSP şifreli değildir, güvenilir ağ kullan. Kameranın kendi internet bağlantısını engellemek için kurulumdan sonra yönlendiricide kameranın MAC adresinin yalnızca WAN erişimini engelle, LAN erişimini koru. Bulut özellikleri ve saat eşitleme etkilenebilir. Kadraj yönlendiricini değiştirmez. Discord veya Escom aramada görüntüyü karşı tarafa iletir.

## Kaynak ve doğrulama

Rust x64 (GNU veya MSVC) ile proje klasöründe `cargo build --release --locked` ve `cargo test --release --locked` çalıştırılabilir. Exe simgesi için GNU ile `windres`, MSVC ile Windows SDK gerekir. Bulunamazsa exe simgesiz derlenir. Derlediğin exe'yi modeller ve onnxruntime.dll ile aynı klasöre koy. Testler için FFmpeg, boş bir yerel TCP 2020 portu ve kapalı sanal kamera gerekir.

41 testin tamamı 22 Aralık 2026’da Windows’ta geçti. Yeniden bağlanma, kayıt ve hata mesajları Linux’ta derlenen bir test sürümünde, yerel RTSP test sunucusuyla 2304 × 1296 akışta denendi. Motor ve kişi takibi 22 Aralık 2026’da gerçek C211 ile denendi: 63 saniyede motor hatası olmadı, kişi beş kez görüntüden çıktı ve beşinde de yeniden bulundu. Yüz takibi yeni yöntemle denenmedi. Discord ve Escom görüşmeleri henüz denenmedi.

- Kamera ayarlarının giriş yöntemi [pytapo](https://github.com/JurajNyiri/pytapo) ve [tapo-v4-protocol](https://github.com/freeKC/tapo-v4-protocol) projelerinden (MIT) uyarlandı.
- [TP-Link RTSP ve ONVIF rehberi](https://www.tp-link.com/us/support/faq/2680/)
- [OBS Studio](https://obsproject.com/) ve [FFmpeg](https://ffmpeg.org/)
- [UltraFace RFB 320](https://github.com/Linzaer/Ultra-Light-Fast-Generic-Face-Detector-1MB) ve [OpenCV Zoo YOLOX](https://github.com/opencv/opencv_zoo/tree/main/models/object_detection_yolox)
- [ONNX Runtime](https://github.com/microsoft/onnxruntime) 1.28.0. Lisans dosyaları bu klasördedir.
