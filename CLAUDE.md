# Serveslot — Claude Code kuralları

Serveslot, sunucu ve masaüstü için bir eklenti sunucusudur: her eklenti ayrı süreçte, native hızda çalışır; kaynaklara
yalnızca manifestte bildirdiği kadar erişir (yetki = dosya tanımlayıcısı); eklentiler
paylaşımlı bellek üzerinden kopyasız konuşur; paketler imzalı, kötü sürüm otomatik
geri alınır. Konum: "native hızda, kopyasız veri akışlı, çökme izole eklenti sunucusu".
Ayrıntı: docs/PROJECT.md (baştan sona okunmaz).

## Ana kural: iddia ölçümle
- Serveslot'un varlık sebebi büyük veride kopyasız yolun ve native hızın rakiplerden
  (Unix soket, gRPC/go-plugin, Extism/wasmtime, Docker/Podman) üstün olmasıdır.
  Bu, Faz 0 kapısında ölçülür; ölçülmeyen üstünlük README'ye veya rapora yazılmaz.
- Her sayı makine ve kaynak dosyayla yazılır (`results/<tarih>-<ad>.json`).
  Sonuç yoksa "ölçülmedi" yazılır. Rakip sayısı literatürden aktarılmaz; ölçülür.
- Kıyas düzeneği iki tarafa da adil olmalı: aynı iş, aynı makine, aynı yük; ayar farkı belgelenir.

## Temel kurallar
- Eklenti = herhangi bir çalıştırılabilir dosya; çalışma zamanıyla Unix soketi üzerinden
  konuşur; dil bağımsızdır (SDK'lar kolaylıktır).
- Çekirdek bu repodadır (crates/serveslot-core, -proto, -sdk; D-023). Serveslot'un
  muskec06/edgeslot ile bağı yoktur: bağımlılık, ortak dal, oradan istek veya oraya
  değişiklik yapılmaz. Çekirdek değişikliği doğrudan burada yapılır.
- Platform sırası: Linux sunucu → Linux masaüstü → macOS → Windows. Platforma özgü kod
  bir arayüzün arkasındadır; desteklenmeyen platformda derleme açık hata verir.
- Bir eklenti çökerse yalnızca o yeniden başlar; gömülü kipte ana uygulama ayakta kalır; testi vardır.
- Belirli bir ürüne bağımlılık çekirdeğe girmez. Rakip kütüphaneleri (gRPC, wasmtime vb.)
  yalnızca kıyas crate'ine girer.
- Dil: Rust (stable), cargo workspace; `cargo fmt`, `clippy -D warnings`, `cargo test`.
  `unsafe` yalnızca fd/mmap/FFI sınırında, gerekçe yorumuyla.

## Komutlar
- Kontrol: `bash scripts/check.sh` · İlerleme özeti: `python3 scripts/progress.py`

## Oturum düzeni

### Okuma sırası (yalnızca bunlar)
1. docs/STATUS.md — sıradaki adım ve son devir notları
2. docs/DECISIONS.md — kalıcı kararlar
3. docs/steps/<faz>/<NN>-*.md — adımın tanımı ("Oku" satırındaki dosyalar dahil)
4. Devir notunda adı geçen ve dokunacağın kod dosyaları
docs/PROJECT.md'yi baştan sona okuma; gerekirse grep ile ilgili bölümü oku. Tüm repoyu tarama.

### Tek adım
- Her oturum TEK adım yapar. Adım dosyasındaki "Kapsam dışı"na dokunma.
- Adım bir oturuma sığmayacak kadar büyükse adım dosyasını NNa/NNb diye böl,
  STATUS'a ekle, yalnızca NNa'yı yap.
- Belirsizlikte en makul seçimi yap, devir notuna yaz, devam et. Kalıcı etkisi
  olan seçimi DECISIONS.md'ye ekle.
- Ürün, maliyet, lisans veya dış hizmet (hesap, ücretli API) kararı gereken yerde dur ve sor.

### Token disiplini
- Dosyaları hedefli oku (grep/rg, satır aralığı); aynı dosyayı tekrar okuma.
- Kontrol için yalnızca `bash scripts/check.sh` çalıştır: tam log /tmp'ye yazılır,
  ekrana yalnızca özet ve hatalar gelir. Uzun çıktı üreten her komutu dosyaya
  yönlendir, `tail`/`grep` ile bak.
- Büyük dosyaları (lock dosyaları, ölçüm dökümleri, build çıktısı, ikili dosya)
  okuma; sayım/özet çıkaran kısa komut kullan.
- Yeni bağımlılık eklemeden önce standart kütüphaneyle çözülüp çözülmediğine bak.
- Kullanıcıya son mesaj en fazla 10 satır: ne yapıldı, test durumu, commit hash'i,
  sıradaki adım. Kod veya dosya içeriği tekrar etme.

### main her zaman yeşil
- main'e yalnızca `bash scripts/check.sh` temizken push edilir. PR açılmaz.
- Adım bitince: check → commit → `git push origin main` → STATUS güncelle (aynı push).

### Yarım kalan adım
Bağlam dolmak üzereyse veya çözülemeyen bir sorun varsa durmadan önce:
- Testler yeşilse: commit + push main; adımı STATUS'ta "yarım" yap.
- Testler kırmızıysa: `wip/<adım-adı>` dalına commit + push; main'de yalnızca
  STATUS güncellenir ("yarım, kod wip/<adım-adı>'nda").
- Her iki durumda devir notuna "Kalan" listesini yaz.

### Devir notu (her adım sonunda, STATUS.md'ye, en fazla 8 satır)
```
### <adım-adı> — tamam|yarım (<commit-hash>)
- Ne var: <dosya/modül> (<önemli fonksiyon/sınıf>), ...
- Sonraki adımın kullanacağı: <arayüz/imza>
- Çalıştır: <tek komut>
- Ölçüm: <varsa sayı + hangi makine>
- Karar: <varsa; kalıcıysa DECISIONS.md'ye de>
- Açık/sorun: <varsa>
- Kalan: <yalnızca yarım adımda>
```

### STATUS.md bakımı (büyümeyi sınırla)
- STATUS.md'de yalnızca mevcut fazın tablosu, SON 3 devir notu ve "Denenip
  alınmayanlar" (en fazla 5 satır: işe yaramayan yaklaşım + neden) durur.
- Eski devir notları docs/history/<faz>.md'ye taşınır; faz bitince tablosu da.

### DECISIONS.md
- Her karar tek satır: `D-NNN | tarih | adım | karar | gerekçe (kısa)`.
- Karar değişirse eski satır silinmez; "→ D-MMM ile değişti" eklenir.
- 60 satırı geçerse değişmiş kararları docs/history/decisions-archive.md'ye taşı.

### Faz kapısı
- Her fazın son adımı kapıdır: `scripts/gate_fazN.py` fazın ölçülebilir hedefini
  uçtan uca sınar. Kapı geçmeden sonraki faza başlanmaz.
- Kapı adımı ayrıca sonraki fazın adım dosyalarını gözden geçirir (ölçüm
  sonuçlarına göre günceller) ve STATUS tablosunu kurar.
- Kapıda "devam / yön değiştir / dur" kararı kullanıcıya sorulur.

### Raporlama
- Her faz sonunda (zorunlu), her 4 tamamlanan adımda bir veya kullanıcı "rapor" isterse.
- docs/reports/YYYY-MM-DD-<faz>-<ara|faz-sonu>.md, en fazla 40 satır, Türkçe,
  docs/reports/TEMPLATE.md biçiminde. Ham veri: `python3 scripts/progress.py`.
- Rapor ayrı oturum değildir; tetiklendiği adımın sonunda aynı push'a girer.

### Dil
- Kullanıcıyla Türkçe ve kısa. Kod, kod yorumları, commit mesajları ve README
  İngilizce. STATUS, devir notları, kararlar, adım dosyaları ve raporlar Türkçe.

## Mevcut faz
Faz 10 (v0.1.0 yayın hazırlığı) kapısı geçti (D-113); sonraki adım kullanıcı kararı: v0.1.0'ı yayınla
(anahtarla, docs/RELEASING.md) / bekle / yön değiştir. Yayınlamanın kendisi kullanıcı onayıdır.
Faz 0–10 kapıları geçti (Faz 4–6 yalnız Linux, D-055/D-063/D-074; Faz 7 D-082; Faz 8 D-100; Faz 9 istisnayla D-112; Faz 10 D-113). macOS/Windows
paketleri ertelendi. v0.1.0 yayını, yayın anahtarı, ücretli imza/denetim ve paket deposu kullanıcı kararıdır.
Lisans çift: AGPL-3.0-only + ticari (D-047).
