    .text
    .p2align 5
    .globl railid_decode_192_asm
railid_decode_192_asm:
    vmovdqu (%rcx), %ymm0                # source: 32 characters
    vpxor %ymm2, %ymm2, %ymm2           # accumulated validity mask

    # 'A'..'Z': (source - 65) clamped to 26 must be unchanged.
    vpaddb V65(%rip), %ymm0, %ymm3
    vpminub V25(%rip), %ymm3, %ymm4
    vpcmpeqb %ymm4, %ymm3, %ymm4
    vpor %ymm4, %ymm2, %ymm2
    vmovdqa %ymm3, %ymm1                # sextets = upper

    # 'a'..'z': (source - 97) clamped to 26, then +26.
    vpaddb V97(%rip), %ymm0, %ymm3
    vpminub V25(%rip), %ymm3, %ymm4
    vpcmpeqb %ymm4, %ymm3, %ymm4
    vpor %ymm4, %ymm2, %ymm2
    vpaddb V26(%rip), %ymm3, %ymm3
    vpblendvb %ymm4, %ymm3, %ymm1, %ymm1

    # '0'..'9': (source - 48) clamped to 10, then +52.
    vpaddb V48(%rip), %ymm0, %ymm3
    vpminub V9(%rip), %ymm3, %ymm4
    vpcmpeqb %ymm4, %ymm3, %ymm4
    vpor %ymm4, %ymm2, %ymm2
    vpaddb V52(%rip), %ymm3, %ymm3
    vpblendvb %ymm4, %ymm3, %ymm1, %ymm1

    vpcmpeqb VMINUS(%rip), %ymm0, %ymm4
    vpor %ymm4, %ymm2, %ymm2
    vpblendvb %ymm4, V62(%rip), %ymm1, %ymm1

    vpcmpeqb VUNDER(%rip), %ymm0, %ymm4
    vpor %ymm4, %ymm2, %ymm2
    vpblendvb %ymm4, V63(%rip), %ymm1, %ymm1

    vpmovmskb %ymm2, %eax
    cmpl $-1, %eax
    jne .Lerror

    vpmaddubsw W8(%rip), %ymm1, %ymm3
    vpmaddwd W16(%rip), %ymm3, %ymm1
    vmovdqu SHUF(%rip), %ymm4
    vpshufb %ymm4, %ymm1, %ymm1
    vmovq %xmm1, (%rdx)
    vpextrd $2, %xmm1, 8(%rdx)
    vextracti128 $1, %ymm1, %xmm1
    vmovq %xmm1, 12(%rdx)
    vpextrd $2, %xmm1, 20(%rdx)
    xorl %eax, %eax
    ret

.Lerror:
    xorl %eax, %eax
    movl %eax, (%rdx)
    movl %eax, 8(%rdx)
    movl %eax, 12(%rdx)
    movl %eax, 16(%rdx)
    movl %eax, 20(%rdx)
    movl $1, %eax
    ret

    .section .rodata
    .align 32
C65:     .byte 0xbf
C97:     .byte 0x9f
C48:     .byte 0xd0
C26:     .byte 26
C10:     .byte 10
C52:     .byte 52
C62:     .byte 62
C63:     .byte 63
CMINUS:  .byte 45
CUNDER:  .byte 95
V65:     .byte 0xbf
         .byte 0xbf
         .byte 0xbf
         .byte 0xbf
         .byte 0xbf
         .byte 0xbf
         .byte 0xbf
         .byte 0xbf
         .byte 0xbf
         .byte 0xbf
         .byte 0xbf
         .byte 0xbf
         .byte 0xbf
         .byte 0xbf
         .byte 0xbf
         .byte 0xbf
         .byte 0xbf
         .byte 0xbf
         .byte 0xbf
         .byte 0xbf
         .byte 0xbf
         .byte 0xbf
         .byte 0xbf
         .byte 0xbf
         .byte 0xbf
         .byte 0xbf
         .byte 0xbf
         .byte 0xbf
         .byte 0xbf
         .byte 0xbf
         .byte 0xbf
         .byte 0xbf
V97:     .byte 0x9f
         .byte 0x9f
         .byte 0x9f
         .byte 0x9f
         .byte 0x9f
         .byte 0x9f
         .byte 0x9f
         .byte 0x9f
         .byte 0x9f
         .byte 0x9f
         .byte 0x9f
         .byte 0x9f
         .byte 0x9f
         .byte 0x9f
         .byte 0x9f
         .byte 0x9f
         .byte 0x9f
         .byte 0x9f
         .byte 0x9f
         .byte 0x9f
         .byte 0x9f
         .byte 0x9f
         .byte 0x9f
         .byte 0x9f
         .byte 0x9f
         .byte 0x9f
         .byte 0x9f
         .byte 0x9f
         .byte 0x9f
         .byte 0x9f
         .byte 0x9f
         .byte 0x9f
V48:     .byte 0xd0
         .byte 0xd0
         .byte 0xd0
         .byte 0xd0
         .byte 0xd0
         .byte 0xd0
         .byte 0xd0
         .byte 0xd0
         .byte 0xd0
         .byte 0xd0
         .byte 0xd0
         .byte 0xd0
         .byte 0xd0
         .byte 0xd0
         .byte 0xd0
         .byte 0xd0
         .byte 0xd0
         .byte 0xd0
         .byte 0xd0
         .byte 0xd0
         .byte 0xd0
         .byte 0xd0
         .byte 0xd0
         .byte 0xd0
         .byte 0xd0
         .byte 0xd0
         .byte 0xd0
         .byte 0xd0
         .byte 0xd0
         .byte 0xd0
         .byte 0xd0
         .byte 0xd0
V25:     .byte 25
         .byte 25
         .byte 25
         .byte 25
         .byte 25
         .byte 25
         .byte 25
         .byte 25
         .byte 25
         .byte 25
         .byte 25
         .byte 25
         .byte 25
         .byte 25
         .byte 25
         .byte 25
         .byte 25
         .byte 25
         .byte 25
         .byte 25
         .byte 25
         .byte 25
         .byte 25
         .byte 25
         .byte 25
         .byte 25
         .byte 25
         .byte 25
         .byte 25
         .byte 25
         .byte 25
         .byte 25
V26:    .byte 26
        .byte 26
        .byte 26
        .byte 26
        .byte 26
        .byte 26
        .byte 26
        .byte 26
        .byte 26
        .byte 26
        .byte 26
        .byte 26
        .byte 26
        .byte 26
        .byte 26
        .byte 26
        .byte 26
        .byte 26
        .byte 26
        .byte 26
        .byte 26
        .byte 26
        .byte 26
        .byte 26
        .byte 26
        .byte 26
        .byte 26
        .byte 26
        .byte 26
        .byte 26
        .byte 26
        .byte 26
V9:     .byte 9
         .byte 9
         .byte 9
         .byte 9
         .byte 9
         .byte 9
         .byte 9
         .byte 9
         .byte 9
         .byte 9
         .byte 9
         .byte 9
         .byte 9
         .byte 9
         .byte 9
         .byte 9
         .byte 9
         .byte 9
         .byte 9
         .byte 9
         .byte 9
         .byte 9
         .byte 9
         .byte 9
         .byte 9
         .byte 9
         .byte 9
         .byte 9
         .byte 9
         .byte 9
         .byte 9
         .byte 9
V52:     .byte 52
         .byte 52
         .byte 52
         .byte 52
         .byte 52
         .byte 52
         .byte 52
         .byte 52
         .byte 52
         .byte 52
         .byte 52
         .byte 52
         .byte 52
         .byte 52
         .byte 52
         .byte 52
         .byte 52
         .byte 52
         .byte 52
         .byte 52
         .byte 52
         .byte 52
         .byte 52
         .byte 52
         .byte 52
         .byte 52
         .byte 52
         .byte 52
         .byte 52
         .byte 52
         .byte 52
         .byte 52
VMINUS:     .byte 45
         .byte 45
         .byte 45
         .byte 45
         .byte 45
         .byte 45
         .byte 45
         .byte 45
         .byte 45
         .byte 45
         .byte 45
         .byte 45
         .byte 45
         .byte 45
         .byte 45
         .byte 45
         .byte 45
         .byte 45
         .byte 45
         .byte 45
         .byte 45
         .byte 45
         .byte 45
         .byte 45
         .byte 45
         .byte 45
         .byte 45
         .byte 45
         .byte 45
         .byte 45
         .byte 45
         .byte 45
VUNDER:     .byte 95
         .byte 95
         .byte 95
         .byte 95
         .byte 95
         .byte 95
         .byte 95
         .byte 95
         .byte 95
         .byte 95
         .byte 95
         .byte 95
         .byte 95
         .byte 95
         .byte 95
         .byte 95
         .byte 95
         .byte 95
         .byte 95
         .byte 95
         .byte 95
         .byte 95
         .byte 95
         .byte 95
         .byte 95
         .byte 95
         .byte 95
         .byte 95
         .byte 95
         .byte 95
         .byte 95
         .byte 95
V62:     .byte 62
         .byte 62
         .byte 62
         .byte 62
         .byte 62
         .byte 62
         .byte 62
         .byte 62
         .byte 62
         .byte 62
         .byte 62
         .byte 62
         .byte 62
         .byte 62
         .byte 62
         .byte 62
         .byte 62
         .byte 62
         .byte 62
         .byte 62
         .byte 62
         .byte 62
         .byte 62
         .byte 62
         .byte 62
         .byte 62
         .byte 62
         .byte 62
         .byte 62
         .byte 62
         .byte 62
         .byte 62
V63:     .byte 63
         .byte 63
         .byte 63
         .byte 63
         .byte 63
         .byte 63
         .byte 63
         .byte 63
         .byte 63
         .byte 63
         .byte 63
         .byte 63
         .byte 63
         .byte 63
         .byte 63
         .byte 63
         .byte 63
         .byte 63
         .byte 63
         .byte 63
         .byte 63
         .byte 63
         .byte 63
         .byte 63
         .byte 63
         .byte 63
         .byte 63
         .byte 63
         .byte 63
         .byte 63
         .byte 63
         .byte 63
W8:
    .byte 64,1,64,1,64,1,64,1,64,1,64,1,64,1,64,1
    .byte 64,1,64,1,64,1,64,1,64,1,64,1,64,1,64,1
W16:
    .word 4096,1,4096,1,4096,1,4096,1,4096,1,4096,1,4096,1,4096,1
SHUF:
    .byte 2,1,0,6,5,4,10,9,8,14,13,12,128,128,128,128
    .byte 2,1,0,6,5,4,10,9,8,14,13,12,128,128,128,128
