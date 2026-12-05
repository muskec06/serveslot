

### faz-1/08-cgroup-v2-olcum — tamam (7742db2)
- Ne var: scripts/cgroup_v2_check.py (qemu + Debian 13 bulut imajı, cloud-init), scripts/vm/cgroup_v2_test.sh (VM içi denetimler); serveslot-stage `hog`, `spin`
- Çalıştır: `sudo python3 scripts/cgroup_v2_check.py --out results/<tarih>-x86-cgroup-v2.json` (~70 s VM; qemu-system-x86, qemu-utils, genisoimage gerekir)
- Ölçüm (results/2026-12-05-x86-cgroup-v2.json; VM: systemd 257, cgroup2, TCG): 14/14; memory.max 32 MiB, cpu.max 20000/100000, spin %20.3, hog 5 OOM öldürmesi, diğerleri aynı pid
- Karar: D-018 (VM ile işlevsel denetim; zamanlama yok). Çıplak makine kapı ölçümü: ölçülmedi (çıplak makine yok).
- Açık: serial-getty ttyS0'ı kapatıyor (SIGHUP) → cloud-init'te maskeleniyor.
