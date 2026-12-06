# 07 — Windows'ta kıyas

**Amaç:** Faz 0/2 kıyasları Windows'ta: halka vs AF_UNIX, adlandırılmış boru, gRPC; dağıtım; medya hattı; native vs wasmtime. Docker: Windows koşucusunda Linux konteyneri yoksa "ölçülemedi".

**Önkoşul:** 06.

**Oku:** docs/BENCHMARKS.md (macOS bölümü); crates/serveslot-bench/src/sys.rs.

**Yapılacaklar**
- serveslot-bench Windows'ta (yol listesi platforma göre; adlandırılmış boru eklenir).
- Rakip ayarları adil: soket/boru tamponları varsayılan ve büyütülmüş (D-031 yöntemi); aynı CI işi içinde kıyas.
- Kaldırılan eklentinin AppContainer profili ve yol ACL girdilerinin temizliği (06c'den taşındı; `DeleteAppContainerProfile`, ACE silme).
- Büyükse 07a (IPC, dağıtım) / 07b (medya, Wasm, Docker).

**Bitti sayılır:** results/<tarih>-x86-win-*.json; BENCHMARKS'a makine adıyla.

**Kapsam dışı:** —
