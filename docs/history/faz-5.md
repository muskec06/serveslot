# Faz 5 — eski devir notları

### faz-5/01-yukseltme-yolu — tamam (0e0cf81, düzeltme 0e549f3)
- Ne var: deb postinst ve rpm %postun yükseltme/geri sürümde `systemctl try-restart`; package_linux.sh `--test-version V` (HEAD'i V olarak paketler, yayınlanmaz); scripts/upgrade_check.py (systemd'li ubuntu:24.04/fedora:42 konteyneri, eski→yeni→eski); linux.yml `upgrade` işi
- Sonraki adımın kullanacağı: upgrade_check.py içindeki systemd konteyneri kalıbı (IMAGES, ex()), örnekleyici
- Çalıştır: `bash scripts/package_linux.sh --out old && bash scripts/package_linux.sh --test-version 0.1.1 --out new && sudo python3 scripts/upgrade_check.py --old old --new new`
- Ölçüm: 28/28 iki mimaride; eklenti kesintisi deb 60–63 ms, rpm 116–186 ms (EPYC 9V74 ve arm64 koşucu, run 47907077430; results/2026-12-07-{x86,arm64}-yukseltme.json)
- Karar: D-058 (paket yükseltmesi çalışan servisi yeniden başlatır)
- Açık: yerelde fedora imajı proxy sertifikası yüzünden kurulamıyor (rpm yalnız CI'da)
