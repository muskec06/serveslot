# 02 — Çekirdekte platform arayüzü

**Amaç:** Linux'a özgü kodu (memfd, futex, Landlock, seccomp, cgroup, ad alanları) arayüzlerin arkasına almak; Linux davranışı aynı kalır.

**Önkoşul:** 01 (kırılan yerlerin listesi).

**Oku:** crates/serveslot-core/src/{sandbox.rs, limits.rs, bus.rs, supervisor.rs}; crates/serveslot-sdk/src/{ring.rs, sys.rs}.

**Yapılacaklar**
- `platform` modülü: paylaşımlı bellek oluşturma/eşleme, bekle/uyandır, sanal alan, sınırlar; Linux uygulaması mevcut kod.
- Desteklenmeyen platformda `compile_error!` ile açık hata.
- Linux ölçümleri değişmemeli: `serveslot-bench fanout` ve `pipeline` tek tekrar, Faz 1 sonuçlarıyla aynı aralıkta.

**Bitti sayılır:** check.sh yeşil; Linux kıyas sayıları Faz 1'den %5'ten fazla kötüleşmedi (results/).

**Kapsam dışı:** macOS uygulamaları (03–05).
