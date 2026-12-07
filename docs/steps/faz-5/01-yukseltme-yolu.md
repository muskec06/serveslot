# 01 — Yükseltme yolu (iki sürüm arası)

**Amaç:** Çalışan servisle `apt/dnf` yükseltmesi: eklentiler, durum ve güvenilen anahtarlar korunur; servis yeni sürümle döner; geri sürüm (downgrade) de çalışır.

**Önkoşul:** Faz 4.

**Oku:** scripts/package_linux.sh, scripts/linux_package_check.sh, docs/INSTALL.md "Upgrade".

**Yapılacaklar**
- Sınama için ikinci sürüm: aynı ağaçtan `VERSION` geçersiz kılınarak paket (yalnız sınama; yayınlanmaz).
- `scripts/upgrade_check.py`: systemd'li koşucuda eski sürümü kur, eklenti çalıştır, yeniye yükselt, eklentinin kesinti süresini ve korunan dosyaları ölç; geri sürüm.
- deb ve rpm için; CI'da (linux.yml veya release.yml) x86_64.

**Bitti sayılır:** yükseltme/geri sürüm yeşil; kesinti süresi results/'ta.

**Kapsam dışı:** Paket deposu (apt/dnf repo) barındırma.
