# 02b — Intel'de 1 MB yerinde okuma kopyadan yavaş

**Amaç:** Xeon 6975P-C'de (CI x86) 1 MB kayıtta yerinde yol (`rust-inplace`, `rust-loan`) kopyalı yoldan yavaş (0,76–0,80×; tüketici CPU 73 vs 59 µs/kayıt); nedeni bulunur, düzeltilir veya sınır olarak belgelenir.

**Önkoşul:** 02.

**Oku:** results/2026-12-12-x86-xeon6975p-odunc-api.json, results/2026-12-12-x86-epyc7763-kopyasiz-taban.json, crates/serveslot-sdk/src/ring.rs (`loan`, `Borrowed`), testee `zc`.

**Yapılacaklar**
- Varsayım: yayıncının yazdığı satırlar onun L2'sinde (2 MB) değiştirilmiş kalır; tüketici her satırı çekirdekler arası gözetlemeyle okur. 4 MB'ta L2 taşar ve yerinde yol yine önde (2,66×). Kanıtla: boyut taraması (256 KB–4 MB), `perf stat` varsa önbellek olayları.
- Deneyler (her biri ölçümle): tüketicide ileri önden getirme, yayıncıda geçici olmayan (NT) yazma veya `commit`te temizleme, okumayı parçalı yapma; kazanç yoksa reddedilenler "Denenip alınmayanlar"a.
- Yerelde (Xeon konteyner) aynı etki var mı (02'de 1 MB yerinde/kopya 0,96×).

**Bitti sayılır:** Intel x86'da 1 MB'ta `rust-loan` ≥1,5× `rust-copy` verim, ya da nedeni ölçümle gösterilip sınır README/PLUGINS'te belgelenir ve D-102 hedefi bu makine için güncellenir (kullanıcıya bildirilir).

**Kapsam dışı:** C/Python SDK; ödünç API'sinin biçimi.
