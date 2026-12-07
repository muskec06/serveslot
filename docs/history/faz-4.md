

### faz-4/07-kurulum-belgeleri — tamam (c2952eb, düzeltme e1fc27e)
- Ne var: docs/INSTALL.md (özet, kurulum, ilk eklenti, yükseltme, kaldırma); scripts/install_doc_check.sh (`<!-- install-check all|deb|rpm [expect=] -->` bloklarını root olarak koşar); README "Quick start (Linux)", başarım iddiaları BENCHMARKS'a bağlı; linux.yml ve release.yml'da sınama
- Sonraki adımın kullanacağı: `sh scripts/install_doc_check.sh deb|rpm <paket klasörü>`
- Çalıştır: temiz konteynerde root: `sh scripts/install_doc_check.sh deb dist`
- Ölçüm: 2 mimari × 5 imajda 7/7 blok yeşil (run 47860422186); doc_check.py 3/3 (yerel); results/2026-12-07-kurulum-belgesi.json
- Bulgu: ilk koşuda `SHA256SUMS-linux-*` .sig'i de yakaladı (10/10 kırmızı) → `$(uname -m)`
- Açık: systemctl blokları ve iki sürüm arası yükseltme sınanmadı (konteynerde systemd yok; tek sürüm var)
