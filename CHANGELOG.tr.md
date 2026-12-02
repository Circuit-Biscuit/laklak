# Değişiklik günlüğü

<!-- Her madde, tek başına okunan kalın bir başlık cümlesiyle başlar (uygulamada Ayarlar › Yenilikler yalnızca onu
     listeler). Sunucu işletenler için olan metin "### Laklak'ı kuranlar ve geliştirenler için" altına yazılır;
     uygulama başlığı "Laklak'ı kuranlar" ile başlayan bölümleri gizler. Sürüm başlıkları ve bölüm sırası
     CHANGELOG.md ile aynı kalır. Yayın yaparken `## Unreleased` başlığını üç dosyada da değiştir. -->

## Unreleased

### Değişenler

- **Daha akıcı ekran paylaşımları.** İzlediğin yayınlar artık 150 ms geriden oynuyor; paylaşanın tarafındaki ya da
  ağdaki kısa bir takılma görüntüyü dondurmak yerine yumuşatılıyor. Ses ve kameralar eskisi kadar hızlı kalıyor.

## [0.16.1] — 2026-12-02

### Değişenler

- **Profilinin tamamı tek yerden düzenleniyor.** Profil sayfandaki Profili düzenle artık resmini, görünen adını,
  durumunu ve fotoğraflarını da içeriyor (Hakkında sekmesinde); yeni Bir alanda sekmesinde de bir alandaki takma
  adını, resmini, durumunu ve Hakkımda yazını düzenlersin. Ayarlar › Profil kartını Profili düzenle ve Profili aç
  düğmeleriyle gösterir; bir alanın menüsündeki Alan profilini düzenle, Bir alanda sekmesini açar. Her Profili
  düzenle düğmesi aynı düzenleyiciyi açar.
- **Profil kartları görünümünü gösteriyor.** Bir isme tıklayınca açılan kart, düz bir renk yerine profil arka planını
  başlık olarak ve avatar çerçeveni kullanır.
- **Kartlarda ve profillerde takma adlar.** Birinin takma adı olan bir alanda, kartı ve profil sayfası önce onu,
  kullanıcı adının yanında da asıl adını gösterir.

## [0.16.0] — 2026-12-01

### Yeni

- **Yankı engellemeyi ve otomatik ses seviyesi kontrolünü kapatabilirsin.** Ayarlar › Ses ve görüntü'de her biri için
  bir anahtar var. İkisi ve gürültü engelleme kapalıyken mikrofonun müzik kalitesinde gönderilir; arkadaşlarına canlı
  müzik çalmak için.
- **Üye listesini yeniden boyutlandır.** Kanal listesinin sağ kenarı gibi, sol kenarından sürükle; çift tıklama
  sıfırlar.
- **Aramalarda yalnızca görüntü.** Aramanın üstündeki bir anahtar, kamerası ya da yayını olmayanları gizler; onlar
  kimin konuştuğunu hâlâ gösteren tek bir şeritte toplanır. Bu cihazda hatırlanır.
- **Ses kanallarında sesliye davet ve sohbeti aç.** Dişlinin yanında iki küçük düğme: biri o kanal için davet
  penceresini açar (bağlantı yeni gelenleri doğrudan kanala getirir), diğeri kanalın sohbetini açar.
- **Profiller.** Birinin kartında Profili aç'a basınca profili ana alanda açılır; üye listesi yerinde kalır.
  Üstte kendi arka planı, çerçeveli avatarı, dilleri, saat dilimi ve genelde çevrimiçi olduğu saatler, ülkesi
  ve zamirleri; sonra Hakkında ve ilgi alanları, ortak noktalarınız (alanlar ve oyunlar), oyunları ve vitrini:
  rozetler, Daily Word, fotoğraflar ve bir metin bloğu, seçtiği sırayla. Telefonda tek sütun.
- **Profilini canlı önizlemeyle düzenle.** Arka plan, vurgu rengi, avatar çerçevesi ve öne çıkan rozet seç,
  blokları kapat ve sürükleyerek sırala, bilgilerini ve ilgi alanlarını doldur; kaydetmeden önce başkalarının
  nasıl göreceğini gör.
- **Favori oyunlar.** Steam mağazasında ara ve kapaklarıyla en fazla altı oyun seç; Steam'de olmayanları adıyla,
  bir renk ya da kendi kapağınla ekle. Rütbeni, ana rolünü ve saatlerini yaz, Grup arıyor'u aç: bir aramaya
  katıldığında ya da üç saat sonra kapanır.
- **Rozetler.** Laklak, Daily Word serileri ve galibiyetleri, aramalarda geçen saatler, yayın ve katıldığın yıl
  için rozet verir, her birinin ne kadar nadir olduğunu ve sıradakine ne kadar kaldığını gösterir; bazıları
  avatar çerçevesi açar. İstediğini profilinden gizle.
- **Alan rozetleri.** Bir alanı yönetebilenler ad, resim ve renkle rozet oluşturup üyelere verir; bunu bir
  profilden ya da Alan ayarları › Rozetler'den yapar ve geri alabilir.
- **Kim oynuyor…?** Üye listesinin üstünden bir oyun seç: önce grup arayanlar, sonra oyunu oynayan herkes
  rütbesine göre. Profil kartları o oyunla başlar.

### Değişenler

- **Daily Word: günde üç kelime ve ipuçları.** Her dilde artık günde üç kelime var, sırayla oynanıyor; günün puanı
  (ve alanına gönderilen sonuç) üçü de bitince geliyor. Takıldın mı? Bir harf göster ya da kelimeyi kısaca anlatan
  bir ipucu al; her biri bir puan götürür.
- **Aramalar ekranı dolduruyor.** Kutucuklar tek satır yerine bütün arama alanını ızgara olarak paylaşır: yayınlar
  ve kameralar dört hücre, diğer herkes bir hücre alır. Konuşmak kimseyi yerinden oynatmaz; nane yeşili halka gösterir.
- **Yeni yayın denetimleri.** Fareyi yayının üstünde gezdir: ayrı pencere sağ üstte; ses, kalite ve tam ekran altta,
  kalite menüsü de aldığın görüntüyü gösterir. İzlemeyi bırak arama çubuğuna taşındı, yayının altındaki kişi satırı da
  tutamacıyla katlanır. O satırın üst kenarını sürükleyerek istediğin kadar büyütebilirsin.
- **Ses kartı nerede olduğunu söylüyor.** "Alan / Kanal · süre" kendi satırında; bağlantı işareti dişlinin yanında,
  bağlantının iyiliğine göre renklenen gerçek bir düğme.

### Düzeltilenler

- **Ekran paylaşımında ses Windows'ta çalışıyor.** Masaüstü uygulaması sesi artık kendisi yakalıyor: bir pencere
  paylaşırsan izleyenler yalnızca o programı duyar; tüm ekranı paylaşırsan bilgisayarının sesini görüşme olmadan
  duyarlar, kimse kendi sesini geri duymaz. Windows 10 (2004 sürümü) veya daha yenisi gerekir.
- **Oyun içi katman oyunun ekranında açılıyor.** Önceden Laklak hangi ekrandaysa orada açılıyordu.
- **Oyun oynarken daha akıcı ekran paylaşımı.** Ekran kartı H.264 kodlayabiliyorsa ekran paylaşımı artık işlemci yerine
  onu kullanıyor; 1440p paylaşmak artık oyununu ve yayını yavaşlatmıyor.
- **Fotoğraf görüntüleyicinin kapatma düğmesine masaüstü uygulamasında ulaşılıyor.** Başlık çubuğunun altında kalıyordu.
- **Küçük görüşme kutucuklarındaki konuşma çerçevesi tam görünüyor.** Üstü ve altı kesiliyordu.
- **Windows uygulamasında fazladan "ekranınızı paylaşıyor" çubuğu yok.** Paylaşımı görüşme çubuğundan durdur.
- **Daily Word: harfler yerinde dönüyor.** Açılma animasyonu artık satırı pencerenin dışına atmıyor.
- **Üye listesi telefonda görünüyor.** Kanaldaki üyeler düğmesi orada hiçbir şey yapmıyordu.

### Laklak'ı kuranlar ve geliştirenler için

- **Profiller sunucu güncellemesi ister.** 0020 numaralı geçiş profil, oyun, rozet ve etkinlik tablolarını
  ekler (aramalardaki süre, yayınlar, kişilerin çevrimiçi olduğu saatler, dört hafta tutulur); mevcut veriye
  dokunulmaz. Yeni yollar: `GET /api/users/{id}/profile`, `PUT /api/me/profile`, `/api/spaces/{id}/badges`,
  `/api/spaces/{id}/games`, `/api/spaces/{id}/players`.
- **Sunucu Steam mağaza aramasını çağırır.** `GET /api/games/search` oyun adlarını `store.steampowered.com`'dan
  sorar (on dakika önbellekte, dakikada en fazla 60 çağrı); uygulamalar kapakları doğrudan Steam'in CDN'inden yükler.

## [0.15.5] — 2026-11-30

### Değişenler

- **Ters logo artık bir uygulama simgesi.** Ayarlar › Görünüm'de diğer uygulama simgeleriyle birlikte seç; bildirim
  alanında yine uygulama simgen görünür. Ayrı Bildirim alanı simgesi ayarı kaldırıldı.

## [0.15.4] — 2026-11-30

### Düzeltilenler

- **Aramalar için güvenlik güncellemesi.** Sunucunun arama şifrelemesinde kullanılan matematik kitaplığında bazı
  işlemcilerde ortaya çıkan bir hata vardı (RUSTSEC-2026-0620). Düzeltilmiş sürüme güncellendi. Sunucu güncellemesi.

## [0.15.3] — 2026-11-30

### Değişenler

- **Bildirim alanı simgesini seç.** Ayarlar › Görünüm › Bildirim alanı simgesi: 0.15.2'deki ters logo (hâlâ varsayılan)
  ya da eskisi gibi uygulama simgesiyle aynısı. Yalnızca masaüstü uygulaması; macOS uygulama simgesini kullanır.

### Düzeltilenler

- **İzleyenler için daha akıcı ekran paylaşımı.** 0.13'ten beri sunucu her izleyiciye ne kadar görüntü
  gönderebileceğini yanlış ölçüyordu; yayınlar tam kaliteye yavaş çıkıyor ve takılıyordu. Artık doğru ölçüyor. Sunucu güncellemesi.

## [0.15.2] — 2026-11-29

### Değişenler

- **Daha parlak bildirim alanı simgesi.** Klasik uygulama simgesinde, saatin yanındaki simge artık logonun tersi: mordan
  turkuaza geçen bir kare üzerinde koyu bir L. Gri simgelerin arasında hemen göze çarpıyor. Uygulama simgesi ve macOS aynı kalıyor.

### Düzeltilenler

- **Eski sunucularda ses tahtası düğmesi yok.** Hâlâ 0.14 çalıştıran bir sunucuda sahipler ve yöneticiler hiçbir şey
  çalamayan bir ses tahtası düğmesi ve yüklemeleri 405 hatasıyla biten bir Sesler sekmesi görüyordu. İkisi de artık
  sunucu 0.15 veya sonrasını çalıştırınca görünüyor.
- **Sesli paylaşım artık sessizce başarısız olmuyor.** Windows bilgisayarının sesini yakalamayı reddettiğinde paylaşım
  hiç başlamıyor ve Sesi paylaş kapatılana kadar hiçbir mesaj çıkmıyordu. Laklak artık bunu söylüyor ve hemen
  "Sessiz paylaş" seçeneğini sunuyor.

## [0.15.1] — 2026-11-29

### Düzeltilenler

- **Ses kartı aramanı yine gösteriyor.** 0.15.0'da arama sırasında adının altındaki satır "Çevrimiçi" olarak
  kalabiliyor, bağlantının sinyal simgesi görünmüyordu. Kanal, arama süresi ve simge yeniden görünüyor.

## [0.15.0] — 2026-11-29

### Yeni

- **Ses kartında ses tahtası.** Ekran paylaşımı ile ayrılma arasındaki yeni düğme alanının seslerini açar: birine
  tıkla, aramadaki herkes kendi ses tahtası ses seviyesinde duysun; kulak simgesi önce yalnızca sana çalar. Favori
  yapmak için bir sese sağ tıkla. Aynı anda bir ses, sonra 3 saniye bekleme. Ses çalan kişinin kutucuğunda ve kanal
  listesinde sesin adı görünür. Ayarlar › Ses ve görüntü'de "Ses tahtası seslerini duy" ve ses tahtası ses seviyesi
  var; birini kendin için susturursan onun sesleri de susar.
- **Alan ayarlarında Sesler.** Yeni Sesleri yönet iznine sahip olanlar MP3, OGG ya da WAV klipler yükler (en fazla 5
  saniye ve 1 MB, alan başına 24), yeniden adlandırır, her birinin seviyesini herkes için ayarlar ve siler. Her alan
  altı Laklak başlangıç sesiyle başlar. Ses tahtasını kullan (herkes için açık) Roller › Ses'te rol ya da kanal başına
  kapatılabilir.
- **Profilinde fotoğraflar.** Ayarlar › Profil'de Hakkımda'nın altına en fazla beş fotoğraf ekle ve sürükleyerek
  sırala. Profil kartında bir sıra halinde görünürler, her alanda aynı; birine tıklayınca tamamını görürsün, oklarla
  (ya da ← →) diğerlerine geçersin, Fotoğrafı kaydet ve Fotoğrafı kopyala da orada. Engellediğin kişiler onları görmez.
- **Profil fotoğrafını bildir.** Fotoğraf görüntüleyicide ⋯ › Fotoğrafı bildir… onu sunucunun yöneticilerine
  gönderir. Ayarlar › Şikayetler'de fotoğrafı görürler ve profilin geri kalanına dokunmadan yalnızca onu
  kaldırabilirler.
- **Oyundan çıkmadan kimin konuştuğunu gör.** Masaüstü uygulaması aramanı, DM'lerini ve @bahsetmelerini oyunun
  üstünde gösterebilir; Ayarlar › Oyun içi arayüz'den aç. Tıklamalar oyuna geçer. Kilidi açmak için Shift + F1
  tuşlarına bas: sustur, sağırlaştır ya da ayrıl, kutuları sürükle veya bir mesaja git. Oyun kenarlıksız ya da
  pencereli modda çalışırken görünür (Windows, macOS, X11'de Linux).

### Düzeltilenler

- **Yüklediğin GIF'ler de duruyor.** GIF'leri otomatik oynat kapalıyken sohbete yüklenen GIF'ler artık, bağlantılardan
  ve GIF seçiciden gelenler gibi, üzerine gelinene kadar bekler.

### Laklak'ı kuranlar ve geliştirenler için

- **Ses tahtası depolaması.** 0017 geçişi `sounds` tablosunu ekler, mevcut her alana altı Laklak başlangıç sesini
  verir ve @everyone için yeni Ses tahtasını kullan iznini açar. Başlangıç klipleri sunucunun içinde gelir; yüklenen
  sesler veri klasöründe sıradan dosyalardır ve bir ses silinince olağan temizlikle gider.
- **0018 numaralı veritabanı geçişi** `profile_photos` tablosunu ve `reports.photo` sütununu ekler.
  `GET /api/users/{id}/photos` birinin profil fotoğraflarını listeler (onunla bir alanı ya da DM'i paylaşanlara;
  engellediği kişilere boş liste), `PATCH /api/me` `photos` alır (sıralı yükleme kimlikleri, en fazla 5, 8 MB'a kadar
  JPG/PNG/WebP/GIF) ve `ServerInfo.photos` uygulamalara sunucuda fotoğraf olduğunu söyler. Kaldırılan fotoğraflar,
  değiştirilen avatarlar gibi yükleme temizliğine gider.
- **Fotoğraf şikayetleri:** `POST /api/users/{id}/photos/{photo}/report` (gövdesi mesaj şikayetindekiyle aynı),
  `photo: true` olan ve fotoğrafın yükleme kimliğini `message_id` olarak taşıyan bir şikayet açar; fotoğraf profilde
  durdukça `Report.photo_url` dolu gelir. `delete` ile çözmek yalnızca o fotoğrafı kaldırır (çözüm `photo_removed`).
  0.15 öncesi yönetici uygulamaları onu boş bir mesaj şikayeti olarak gösterir; oradaki Sil fotoğrafı kaldırır.

## [0.14.0] — 2026-11-29

### Yeni

- **Laklak artık Türkçe ve Almanca konuşuyor.** Ayarlar › Dil (ya da giriş sayfasındaki küre) uygulamayı İngilizce,
  Türkçe ve Almanca arasında değiştirir; Almanca hâlâ beta. Yenilikler de çevrildi, eski sürümler İngilizce kalır.
- **Güncellemeden sonra Yenilikler.** Laklak güncellenince, en son kullandığın sürümden beri neyin değiştiğini
  gösteren bir pencere açılır. "Güncellemelerden sonra bunu gösterme"yi işaretlersen durur. Ayarlar › Yenilikler
  tekrar açar ve her sürümü satır satır listeler: ayrıntı için bir satıra, ya da oraya gitmek için ayarların altındaki
  sürüm numarasına tıkla.
- **Kanalı çoğalt.** Bir kanala sağ tık › Kanalı Çoğalt, aynı ada, konuya, kategoriye ve izinlere sahip boş bir kopya
  yapar (asıl kanal salt okunursa kopya da öyle).
- **Biri yayına çıkınca duy.** Aramanda biri ekranını paylaşmaya başlayınca kısa yükselen, bırakınca alçalan bir ses
  çalar. Ayarlar › Bildirimler › Sesler bunları diğerleriyle birlikte kapatır.
- **Sorunun bağlantı olup olmadığını gör:** ses kartındaki sinyal simgesi bağlantını yeşil, sarı ya da kırmızı gösterir;
  tıklarsan ping, paket kaybı, jitter, ne gönderip aldığın ve ayrıntıları hata bildirimleri için kopyalayan bir düğme
  çıkar. Başkaları, kutucuğunda yalnızca hattın kötüyse bir rozet görür.
- **Ekran paylaşımlarını istediğinde izle.** Aramandaki paylaşım, Yayını izle'ye tıklayana kadar bir kart olarak durur
  ve o zamana dek hiçbir şey inmez; İzlemeyi bırak sağ üsttedir. Biri yayına başlayınca kısa bir ses duyar ve İzle düğmeli bir
  kart görürsün. İkisi de Ayarlar › Ses ve görüntü'de birer anahtardır: "Ekran paylaşımlarını otomatik aç" (varsayılan
  kapalı) ve "Biri yayın açtığında haber ver".
- **Cihazları olduğun yerden değiştir:** ses kartındaki mikrofon, kulaklık ya da kamera düğmesine sağ tıkla (telefonda
  basılı tut); cihazları, canlı mikrofon seviyesini, gürültü engellemeyi, genel ses seviyeni ve kamera kalitesini
  görürsün. Düz tık yine sessize alır, sağırlaştırır ya da kamerayı açar.
- **Biri yayınını izlemeye başlayınca duy:** paylaşırken kısa, iki notalı bir ses.
- **Yayını ayır:** birinin ekranını izlerken Ayır onu oyununun üstünde duran küçük bir pencereye taşır, Laklak'taki bir
  kart da geri getirir. Android'de izlerken uygulamadan çıkarsan sistemin küçük penceresi devralır.
- **Ekran paylaşımı hazırları:** paylaşırken yanan ekran düğmesine tıkla; Metin ve ayrıntı, Akıcı oyun, Düşük bant
  genişliği ve kendi kayıtlı hazırların, Paylaşım sesi anahtarı ve tüm ayarlar orada. Kaydettiğin hazırlar diğer
  cihazlarına da gelir.
- **Kişi başına ses seviyesi:** aramandaki birine (kanal listesinde ya da kutucuğunda) sağ tıkla; sesi 0–200%, yayını
  için ayrı bir ses seviyesi ve yalnızca senin için Sustur çıkar. Hesabına kaydedilir ve tüm cihazlarında geçerli olur.
- **Moderatörler birini herkes için susturabilir ya da aramadan çıkarabilir** (yeni Üyeleri sustur ve Üyeleri taşı
  izinleri); susturma, bir moderatör kaldırana kadar sürer.
- **Bir mesajın bağlantısını kopyala.** Mesaja sağ tık › Mesaj Bağlantısını Kopyala. Sohbette bağlantıya tıklamak ya
  da tarayıcıda açmak seni özel mesaja götürür.
- **Favoriler.** Kanala sağ tık › Favorilere Ekle onu alanının en üstüne koyar. Ayarlar › Bildirimler › Yalnızca
  favoriler bildirsin diğer kanalları sessiz tutar: okunmamışları yine gösterirler, özel mesajlar ve @bahsetmeler
  her zaman ulaşır. Hesabına kaydedilir, telefonun ve bilgisayarın aynı olur.
- **Bağlantı önizlemesini kaldır.** Kendi mesajına sağ tık › Bağlantı Önizlemesini Kaldır, önizlemeleri kalıcı olarak
  gizler; düzenlesen de geri gelmez.
- **Duyuru ve Kurallar kanalları.** Kanal oluştururken artık Metin, Ses, Duyuru ve Kurallar seçilebilir. Duyuru
  kanalında yalnızca seçtiğin roller yazabilir (İzinler hemen ardından açılır); herkes okur ve tepki verir. Kurallar
  kanalı salt okunurdur, yeni üyeler önce oraya düşer ve "Okudum" onları sohbete geçirir. İkisi de kategorilerinin en
  üstünde durur, simge olarak gerçek bir megafon ve bir kitap alırlar. Zaten sahip olduğun salt okunur kanallar artık
  duyuru kanalıdır ve eskisi gibi çalışır.
- **Bot tuzağı.** Kanalı düzenle › Bot tuzağı bir kanalı spam botları için tuzağa çevirir: orada yazan hemen banlanır
  ve son bir saatteki mesajları silinir. Mesajları yönetme izni olanlar asla yakalanmaz. Kanal bir uyarı işareti, bir
  banner ve mesaj kutusunda bir uyarı alır, uygulama yazmadan önce sorar. Yakalananlar Alan ayarları › Yasaklılar'da
  görünür, Banı kaldır her zamanki gibi çalışır.
- **Yavaş mod.** Kanalı düzenle › Yavaş mod, insanları mesajlar arasında 5 saniyeden bir saate kadar bekletir; mesaj
  kutusu ne kadar kaldığını gösterir. Mesajları yönetme izni olanlar yavaşlatılmaz.
- **Fare geri ve ileri düğmeleri**, bir tarayıcıdaki gibi gezdiğin kanallar ve alanlar arasında gider.
- **Gizlilik ve güvenlik** Ayarlar'da: sana kimin mesaj atabileceğini (alanlarındaki kişiler ya da hiç kimse), kimin
  arayabileceğini (mesajlarla aynı ya da hiç kimse) ve başkalarının yazdığını görüp görmeyeceğini seç. Zaten sahip
  olduğun sohbetler açık kalır. Engellenenler listesi Hesabım'dan buraya taşındı.
- **Kalabalık bir alanı sessizleştir:** alana sağ tık › Bu Alanda Gizlilik, ortak başka bir alanınız yoksa üyelerinden
  gelen DM'leri ve aramaları durdurur.
- **Alan başına bir profil:** alana sağ tık › Alan Profilini Düzenle, orada zaten ayarlayabildiğin takma ad ve durumun
  yanında farklı bir resim ve Hakkımda vermeni sağlar, önizlemeli. Yalnızca o alandakiler görür; Ana profile sıfırla
  her zamanki profiline döner.
- **Yazabildiğin arama filtreleri:** from:, in:, has: (image, file, link, video), mentions:, bir tarihle before: /
  after: / on: ve pinned:. Her biri bir çipe dönüşür, yazarken kişi ve kanal önerilir. Tam ifade için kelimeleri
  "tırnak" içine al, -kelime bir kelimeyi dışarıda bırakır, aradığın kelimeler sonuçlarda vurgulanır.

### Değişenler

- **Yanan ekran düğmesi paylaşım menüsünü açar.** Paylaşırken ona tıklamak, paylaşımı durdurmak yerine paylaşım
  penceresini açar. Paylaşımı durdur onun son satırıdır ve Yayın ayarlarında kalır. Yerleşik hazırlar artık Metin ve
  ayrıntı (1080p, 15 fps), Akıcı oyun (720p, 60 fps) ve Düşük bant genişliği (720p, 30 fps).
- **Sabit notları silinebilir.** "… bir mesajı sabitledi" satırının üstüne gelip çöp kutusuna tıkla ya da sağ tık ›
  Notu Sil; sabitleyen ve Mesajları yönetme izni olan herkes silebilir. Bir mesajın sabitini kaldırmak artık notunu da
  kaldırır.
- **Ses kanallarındaki kişiler A–Z sıralanır**, böylece biri katılınca, konuşunca ya da yayına çıkınca kimse yer
  değiştirmez. Aramada kendi kutucuğun ilk sırada kalır.
- **Daha büyük durum rozetleri.** Avatarlardaki nokta büyüdü; şekli (nokta, ay, çubuk, halka) yalnızca rengiyle değil,
  bir bakışta okunur.
- **Yayındayken paylaşım sesi açılıp kapanır.** Yayın ayarlarında Sesi paylaş artık ekranın sesini pencereyi yeniden
  seçmeden hemen kapatır ya da açar. Paylaşım sessiz başladıysa "Sesle yeniden paylaş" pencereyi bir kez daha sorar.
- **GIF'ler hareketsiz kalır**, sen üzerine gelene ya da açana kadar. Ayarlar › Görünüm › GIF'leri otomatik oynat eski
  usulü geri getirir.

### Düzeltilenler

- **Uygulama sesleri seçtiğin hoparlörlerde çalar.** Mesaj, katılma, sessize alma ve diğer Laklak sesleri, Ayarlar ›
  Ses ve görüntü başka bir çıkış seçse bile sistemin varsayılan çıkışını kullanıyordu; artık seçileni izliyor (bunu
  yapamayan Safari hariç).

### Laklak'ı kuranlar ve geliştirenler için

- **Ekran paylaşımları yalnızca izleyenlere gider.** Arama sunucusu bir ekran paylaşımını ve sesini yalnızca izlemek
  isteyen uygulamalara iletir; 0.15 öncesi uygulamalar hâlâ her paylaşımı alır, böylece karışık sürümler çalışmaya
  devam eder.
- **İki yeni rol izni, Üyeleri sustur ve Üyeleri taşı** (Ses grubu). Sahipler ve yöneticilerde vardır; moderatör
  rollerine Alan ayarları › Roller'den ver. Sunucu susturmaları sunucunun belleğinde durur: yeniden başlatma onları
  kaldırır.
- **0014 numaralı veritabanı geçişi** başlangıçta çalışır: kanallar bir tür (`text`, `announcement`, `rules`), yavaş
  mod ve bir bot tuzağı anahtarı kazanır; bağlantı önizlemeleri kaldırılabilir. Salt okunur olan kanallar duyuru
  kanalı olur ve kimin yazabileceği korunur. `CreateChannel` `channel_type` alır; `UpdateChannel` `channel_type`,
  `slow_mode` (0–21600 saniye) ve `bot_trap` alır.
- **Eski uygulamalar ve bot tuzağı:** bu sürümden önceki uygulamalar (güncellenene kadar Android) tuzak kanalında uyarı
  göstermez, bu yüzden kullanıcıları önce sorulmadan banlanır. Tuzak kanallarına, kimse yanlışlıkla yazmasın diye ad
  ve açıklama ver.
- **Yavaş mod 429 döner**, biri çok erken yazınca `code: "slow_mode"` ve `retry_after_ms` ile. Eski uygulamalar mesajı
  hata olarak gösterir.
- **Arama API filtreleri:** `/api/search` ayrıca `has` (image, file, link, video), `mentions` (bir kullanıcı kimliği),
  `pinned=true` ve `since` / `until` (unix ms) alır; `q` "tırnaklı ifadeleri" ve -kelime'yi anlar. `before` hâlâ
  sayfalama imlecidir.
- **15 numaralı geçiş** `members.avatar_id` ve `members.about` ekler (alan başına profil). `Member` ve
  `PATCH /api/spaces/{id}/members/{user}` `avatar` ve `about` kazanır.
- **Gizliliği sunucu uygular:** eşitlenen `dm_from`, `calls_from` ve `dm_blocked_spaces` ayarları bir DM açılırken,
  ilk mesajda, çağrılarda ve 1:1 arama başlatırken denetlenir; reddedilenler `dm_closed` ya da `call_closed` koduyla
  403 döner. Ayarları kaydetmek artık bir uygulamanın göndermediği anahtarları korur, böylece eski uygulamalar
  bilmedikleri ayarları silmez; bu anahtarları olmayan hesaplar bugünkü kurallarla devam eder.
