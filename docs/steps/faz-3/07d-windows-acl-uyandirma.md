# 07d — Windows'ta ACL temizliği, boşta uyandırma, Docker

**Amaç:** Kaldırılan eklentinin AppContainer profili ve yol ACL girdileri temizlenir. Uyandırmanın 2 ms diliminin boşta CPU'su ölçülür. Docker: Windows koşucusunda Linux konteyneri denenir, yoksa "ölçülemedi".

**Önkoşul:** 07c.

**Oku:** crates/serveslot-core/src/platform/windows/sandbox.rs; crates/serveslot-proto/src/platform/windows.rs (`wait`).

**Yapılacaklar**
- Kaldırılan eklentinin AppContainer profili (`DeleteAppContainerProfile`) ve yol ACE'leri silinir; testi vardır.
- Boşta bekleyen abonenin CPU'su ölçülür (03'ten açık).
- Servis denetiminde v3 geri almadan sonra kısa ömürlü v2'nin nedeni (`rt_v2_starts_after_v3`).
- Docker: Windows koşucusunda Linux konteyneri denenir; yoksa "ölçülemedi".

**Bitti sayılır:** testler yeşil; results/<tarih>-x86-win-uyandirma.json.

**Kapsam dışı:** —
