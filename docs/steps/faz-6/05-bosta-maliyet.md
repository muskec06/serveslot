# 05 — Boşta maliyet (masaüstü)

**Amaç:** Dizüstünde boşta serveslotd + eklentiler pil ve bellek yemez: uyanma sayısı, CPU, RSS bütçesi; uyku/uyanma sonrası doğru çalışma.

**Önkoşul:** 01.

**Oku:** scripts/observe_overhead.py, crates/serveslotd/src/status.rs, results/2026-12-08-gate-faz5.json (RSS 5,0 MB x86).

**Yapılacaklar**
- Ölçüm betiği: boşta 10 eklentiyle saniyede uyanma (`/proc/<pid>/sched`, `perf` yoksa sched sayaçları), CPU %, RSS; kullanıcı ve sistem kipi.
- Gereksiz periyodik uyanmalar (yoklama, 2 s metrik yazımı kapalıyken) kaldırılır; RSS ≤ 5 MB (x86 ve arm64) korunur, aşarsa nedeni bulunur.
- Saat sıçraması / askıya alma benzetimi (SIGSTOP/SIGCONT, CLOCK_MONOTONIC vs BOOTTIME): sağlık zamanlayıcıları yanlış yeniden başlatma yapmaz; testi var.

**Bitti sayılır:** ölçüm results/'ta; boşta uyanma ve RSS hedefleri DECISIONS'ta yazılı ve tutuyor.

**Kapsam dışı:** Gerçek pil ölçümü (donanım gerekir).
