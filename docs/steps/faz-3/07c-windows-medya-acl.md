# 07c — Windows'ta medya hattı; ACL temizliği; boşta uyandırma

**Amaç:** Medya hattı kıyası Windows'ta (bench ve serveslotd altındaki eklentiler). Docker: Windows koşucusunda Linux konteyneri yoksa "ölçülemedi". Kaldırılan eklentinin AppContainer profili ve ACL girdileri temizlenir. Uyandırmanın 2 ms diliminin boşta CPU'su ölçülür.

**Önkoşul:** 07b.

**Oku:** crates/serveslot-bench/src/{pipeline,plugin}.rs; tests/media_plugins.rs.

**Yapılacaklar**
- `pipeline`, `plugin-*` komutları Windows'ta (07a'nın Setup/Listener düzeni); tests/media_plugins.rs Windows'ta.
- Kaldırılan eklentinin AppContainer profili (`DeleteAppContainerProfile`) ve yol ACE'leri silinir; testi vardır.
- Boşta bekleyen abonenin CPU'su ölçülür (03'ten açık).
- Docker: Windows koşucusunda Linux konteyneri denenir; yoksa "ölçülemedi".

**Bitti sayılır:** results/<tarih>-x86-win-medya*.json; BENCHMARKS Windows bölümü tamamlanır.

**Kapsam dışı:** —
