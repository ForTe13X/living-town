# Hand-Written x86-64 AVX2 (256-bit) RGBA8 -> RGB24 Frame Compactor (Windows x64 ABI)
# Processes 8 pixels (32 RGBA bytes -> 24 RGB bytes) per unrolled AVX2 iteration via vpshufb + vextracti128.
#
# Signature (Windows x64 ABI):
#   void whiteout_avx2_rgba_to_rgb24(const uint8_t* src /*rcx*/, uint8_t* dst /*rdx*/, uint64_t num_pixels /*r8*/);
#   int  whiteout_avx2_version(void);

.section .rodata
.align 32
.Lshuf_rgba_rgb:
    # Lane 0 (pixels 0..3): pack 12 RGB bytes to bytes 0..11, zero 12..15
    .byte 0, 1, 2, 4, 5, 6, 8, 9, 10, 12, 13, 14, -1, -1, -1, -1
    # Lane 1 (pixels 4..7): pack 12 RGB bytes to bytes 0..11, zero 12..15
    .byte 0, 1, 2, 4, 5, 6, 8, 9, 10, 12, 13, 14, -1, -1, -1, -1

.text
.globl whiteout_avx2_version
whiteout_avx2_version:
    movl $20261214, %eax
    ret

.globl whiteout_avx2_rgba_to_rgb24
whiteout_avx2_rgba_to_rgb24:
    # rcx = src (RGBA), rdx = dst (RGB), r8 = num_pixels
    # Need >= 12 pixels remaining so overlapping 16-byte stores never write past end of dst!
    cmpq $12, %r8
    jb .Lscalar_tail

    vmovdqa .Lshuf_rgba_rgb(%rip), %ymm4
    leaq -4(%r8), %r9          # safe_limit = num_pixels - 4 (guarantees 16-byte tail room!)
    xorq %r10, %r10            # pixel counter = 0

.align 16
.Lavx2_loop:
    # Load 8 RGBA pixels (32 bytes) in a single 256-bit AVX2 load
    vmovdqu (%rcx), %ymm0
    # Compact both 128-bit lanes simultaneously: lane0 -> 12 bytes, lane1 -> 12 bytes!
    vpshufb %ymm4, %ymm0, %ymm1
    # Extract high 128-bit lane (pixels 4..7 -> 12 valid RGB bytes)
    vextracti128 $1, %ymm1, %xmm2
    # Store 16 bytes for pixels 0..3 at dst+0 (bytes 12..15 overwritten immediately by next store!)
    vmovdqu %xmm1, (%rdx)
    # Store 16 bytes for pixels 4..7 at dst+12 (bytes 24..27 overwritten by next iter; safe since r9 = n-4!)
    vmovdqu %xmm2, 12(%rdx)

    addq $32, %rcx
    addq $24, %rdx
    addq $8, %r10
    lea 8(%r10), %rax
    cmpq %r9, %rax
    jbe .Lavx2_loop

    vzeroupper
    subq %r10, %r8

.Lscalar_tail:
    testq %r8, %r8
    jz .Ldone
.Lscalar_loop:
    movzbl (%rcx), %eax
    movb %al, (%rdx)
    movzbl 1(%rcx), %eax
    movb %al, 1(%rdx)
    movzbl 2(%rcx), %eax
    movb %al, 2(%rdx)
    addq $4, %rcx
    addq $3, %rdx
    decq %r8
    jnz .Lscalar_loop

.Ldone:
    ret
