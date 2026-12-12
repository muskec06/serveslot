// Numbers from libc 0.2.191 (gnu targets); the native ABI is checked
// against `libc` by `native_table_matches_libc`. Edit all four ABIs together.

/// System call numbers of one ABI, as the seccomp filter needs them.
pub struct Abi {
    pub name: &'static str,
    pub audit_arch: u32,
    /// x32 calls share x86_64's arch value and set this bit in nr.
    pub x32_bit: bool,
    pub denied: &'static [u32],
    pub clone: u32,
    pub clone3: u32,
    pub socket: u32,
    /// Calls whose first argument is a target pid or tgid (kill, tgkill,
    /// rt_sigqueueinfo, rt_tgsigqueueinfo, pidfd_open): refused for the
    /// runtime's own pid and process group.
    pub signal_pid: &'static [u32],
    /// mknod (absent on aarch64) and mknodat: device nodes are refused.
    pub mknod: Option<u32>,
    pub mknodat: u32,
    /// The multiplexed socket call (i386; arm OABI), whose arguments BPF
    /// cannot read.
    pub socketcall: Option<u32>,
}

pub const ABIS: [Abi; 4] = [
    Abi {
        name: "x86_64",
        audit_arch: 0xC000003E,
        x32_bit: true,
        // absent: umount stime clock_settime64 clock_adjtime64
        denied: &[
            165, 166, 155, 161, 101, 246, 320, 175, 313, 176, 169, 167, 168, 321, 298, 250, 248,
            249, 272, 308, 163, 179, 103, 304, 303, 323, 310, 311, 164, 227, 305, 159, 425, 426,
            427, 430, 432, 431, 433, 429, 428, 442, 170, 171, 153, 172, 173, 300, 438, 440, 112,
            109, 200,
        ],
        clone: 56,
        clone3: 435,
        socket: 41,
        signal_pid: &[62, 234, 129, 297, 434],
        mknod: Some(133),
        mknodat: 259,
        socketcall: None,
    },
    Abi {
        name: "i386",
        audit_arch: 0x40000003,
        x32_bit: false,
        // absent: kexec_file_load
        denied: &[
            21, 22, 52, 217, 61, 26, 283, 128, 350, 129, 88, 87, 115, 357, 336, 288, 286, 287, 310,
            346, 51, 131, 103, 342, 341, 374, 347, 348, 79, 25, 264, 404, 343, 405, 124, 425, 426,
            427, 430, 432, 431, 433, 429, 428, 442, 74, 121, 111, 110, 101, 338, 438, 440, 66, 57,
            238,
        ],
        clone: 120,
        clone3: 435,
        socket: 359,
        signal_pid: &[37, 270, 178, 335, 434],
        mknod: Some(14),
        mknodat: 297,
        socketcall: Some(102),
    },
    Abi {
        name: "aarch64",
        audit_arch: 0xC00000B7,
        x32_bit: false,
        // absent: umount stime clock_settime64 clock_adjtime64 iopl ioperm
        denied: &[
            40, 39, 41, 51, 117, 104, 294, 105, 273, 106, 142, 224, 225, 280, 241, 219, 217, 218,
            97, 268, 89, 60, 116, 265, 264, 282, 270, 271, 170, 112, 266, 171, 425, 426, 427, 430,
            432, 431, 433, 429, 428, 442, 161, 162, 58, 262, 438, 440, 157, 154, 130,
        ],
        clone: 220,
        clone3: 435,
        socket: 198,
        signal_pid: &[129, 131, 138, 240, 434],
        mknod: None,
        mknodat: 33,
        socketcall: None,
    },
    Abi {
        name: "arm",
        audit_arch: 0x40000028,
        x32_bit: false,
        // absent: umount stime iopl ioperm
        denied: &[
            21, 52, 218, 61, 26, 347, 401, 128, 379, 129, 88, 87, 115, 386, 364, 311, 309, 310,
            337, 375, 51, 131, 103, 371, 370, 388, 376, 377, 79, 262, 404, 372, 405, 124, 425, 426,
            427, 430, 432, 431, 433, 429, 428, 442, 74, 121, 111, 367, 438, 440, 66, 57, 238,
        ],
        clone: 120,
        clone3: 435,
        socket: 281,
        signal_pid: &[37, 268, 178, 363, 434],
        mknod: Some(14),
        mknodat: 324,
        socketcall: Some(102),
    },
];
