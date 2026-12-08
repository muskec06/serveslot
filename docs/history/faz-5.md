# Faz 5 — eski devir notları

### faz-5/01-yukseltme-yolu — tamam (0e0cf81, düzeltme 0e549f3)
- Ne var: deb postinst ve rpm %postun yükseltme/geri sürümde `systemctl try-restart`; package_linux.sh `--test-version V` (HEAD'i V olarak paketler, yayınlanmaz); scripts/upgrade_check.py (systemd'li ubuntu:24.04/fedora:42 konteyneri, eski→yeni→eski); linux.yml `upgrade` işi
- Sonraki adımın kullanacağı: upgrade_check.py içindeki systemd konteyneri kalıbı (IMAGES, ex()), örnekleyici
- Çalıştır: `bash scripts/package_linux.sh --out old && bash scripts/package_linux.sh --test-version 0.1.1 --out new && sudo python3 scripts/upgrade_check.py --old old --new new`
- Ölçüm: 28/28 iki mimaride; eklenti kesintisi deb 60–63 ms, rpm 116–186 ms (EPYC 9V74 ve arm64 koşucu, run 47907077430; results/2026-12-07-{x86,arm64}-yukseltme.json)
- Karar: D-058 (paket yükseltmesi çalışan servisi yeniden başlatır)
- Açık: yerelde fedora imajı proxy sertifikası yüzünden kurulamıyor (rpm yalnız CI'da)

### faz-5/02-dayaniklilik — tamam (cfbc870)
- Ne var: scripts/soak.py (10 src→sink çifti 4 KiB×1000/s, 5 ticker, 2 çökücü; 15 s'de bir SIGKILL, 60 s'de bir imzalı paket kur/kaldır; 10 ölçüt); serveslot-stage sink `--repeat`; linux.yml `soak` işi (`soak_minutes`, varsayılan 10)
- Sonraki adımın kullanacağı: soak.py örnekleyicisi (rss/fds/threads/shm/state) metrik alanları için referans
- Çalıştır: `sudo python3 scripts/soak.py --duration 7200`
- Ölçüm: 120 dk 10/10 iki mimaride; RSS 4298→4340 KB (x86, EPYC 7763), 3792→3824 KB (arm64); fds 95, thread 36 sabit; 479 öldürme, 80 kurulum, 39 kaldırma, kayıp 0 (run 47980925340; results/2026-12-08-{x86,arm64}-dayaniklilik.json)
- Karar: D-059 (dayanıklılık ölçütleri)
- Açık: soak kaynakları öldürmez (sıra 0'dan başlar, kayıp gibi görünür)
