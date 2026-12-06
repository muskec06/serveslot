# 01 — Windows deneme ortamı

**Amaç:** Windows'ta derleme/test çalıştırılabilen CI; bugün nerede kırıldığını görmek.

**Önkoşul:** Faz 2 kapısı.

**Oku:** .github/workflows/macos.yml (şablon); scripts/ci_build.py; docs/plans/macos-kirilma.md (biçim).

**Yapılacaklar**
- `.github/workflows/windows.yml` (windows-2025, x86_64-pc-windows-msvc): araç zinciri, `ci_build.py` ile crate başına derleme denemesi, hatalar ek açıklama olarak.
- Kırılma listesi docs/plans/windows-kirilma.md: crate/modül → Unix'e özgü çağrı (fd, SCM_RIGHTS, mmap, futex/ulock, fork/exec, sinyal, setsid, rlimit).
- Tasarım notu (aynı dosyada): tanımlayıcı geçişi yerine handle çoğaltma (çalışma zamanı `DuplicateHandle` ile eklenti sürecine verir, değeri kontrol kanalından yollar); kontrol kanalı AF_UNIX (Windows 10 1803+) mı adlandırılmış boru mu; uyandırma için olay nesneleri (WaitOnAddress süreçler arası değil).

**Bitti sayılır:** CI'da `cargo build` denemesi koştu; liste ve tasarım notu repoda; sonuç results/<tarih>-x86-windows-ortam.json.

**Kapsam dışı:** Kod taşıma.
