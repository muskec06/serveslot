# 08 — cgroup v2 ve çıplak makine ölçümü

**Amaç:** Faz 0'da ölçülemeyenleri ölçmek: cgroup v2 devri (Delegate=yes) ve VM gürültüsüz sayılar.

**Oku:** docs/SERVER.md; scripts/systemd_check.py, gate_faz0.py.

**Yapılacaklar**
- cgroup v2'li ortam (VM, kapsayıcı ya da CI koşucusu) bulunur; eklenti başına memory.max/cpu.max ve OOM'da
  yalnız eklentinin ölmesi sınanır. Dış hizmet/ücret gerekiyorsa kullanıcıya sorulur.
- Kapı kıyasları mümkünse çıplak makinede tekrar.

**Bitti sayılır:** cgroup v2 testi repoda; ya da "ölçülmedi + neden".

**Kapsam dışı:** macOS/Windows.
