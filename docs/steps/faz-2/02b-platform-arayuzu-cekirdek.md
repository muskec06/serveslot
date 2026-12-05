# 02b — Platform arayüzü: çekirdek

**Amaç:** serveslot-core'daki Linux'a özgü kodu (Landlock, seccomp, ad alanları, /dev gizleme, PDEATHSIG, cgroup, `/proc`) arayüzlerin arkasına almak.

**Önkoşul:** 02a.

**Oku:** docs/plans/macos-kirilma.md; crates/serveslot-core/src/{sandbox.rs, supervisor.rs (ChildSetup), limits.rs, bus.rs}.

**Yapılacaklar**
- `serveslot_core::platform`: çocuk süreç hazırlığı (sanal alan, kullanıcı, ad alanı, ebeveyn ölünce ölme), sınırlar (cgroup/RLIMIT), süreç bilgisi (`/proc`); Linux uygulaması mevcut kod.
- Arayüz macOS'ta neyin karşılanacağını belgeleyen tip/özelliklerle (Isolation alanları) uyumlu olmalı.
- sdk/sys.rs GPIO ioctl'leri Linux'a özgü cihaz modülü olarak işaretlenir.

**Bitti sayılır:** check.sh yeşil; sandbox ve smoke testleri değişmeden geçer; macOS'ta hata yine tek ve açık.

**Kapsam dışı:** macOS uygulamaları (03–05).
