    .text
    .p2align 5
    .globl railid_decode_192_avx512
railid_decode_192_avx512:
    vmovdqu ymm0, ymmword ptr [rdi]          // 32 Base64URL characters
    vpaddb ymm2, ymm0, ymmword ptr [rip+A512_V65]
    vpaddb ymm3, ymm0, ymmword ptr [rip+A512_V97]
    vpaddb ymm4, ymm0, ymmword ptr [rip+A512_V48]

    // Unsigned range checks: value <= limit. Wrapped bytes are > limit.
    vpcmpub k1, ymm2, ymmword ptr [rip+A512_V25], 2
    vpcmpub k2, ymm3, ymmword ptr [rip+A512_V25], 2
    vpcmpub k3, ymm4, ymmword ptr [rip+A512_V9], 2
    vpcmpeqb k4, ymm0, ymmword ptr [rip+A512_VMINUS]
    vpcmpeqb k5, ymm0, ymmword ptr [rip+A512_VUNDER]
    korq k6, k1, k2
    korq k7, k3, k4
    korq k6, k6, k7
    korq k6, k6, k5
    // KORTESTD checks only the 32 bits a 256-bit compare produces.
    kortestd k6, k6
    jnc .La512_error

    vmovdqa ymm1, ymm2                          // sextets = upper
    vpaddb ymm1 {{k2}}, ymm1, ymmword ptr [rip+A512_D_LOWER]
    vpaddb ymm1 {{k3}}, ymm1, ymmword ptr [rip+A512_D_DIGIT]
    vpaddb ymm1 {{k4}}, ymm1, ymmword ptr [rip+A512_D_MINUS]
    vpaddb ymm1 {{k5}}, ymm1, ymmword ptr [rip+A512_D_UNDER]

    vpmaddubsw ymm2, ymm1, ymmword ptr [rip+A512_W8]
    vpmaddwd ymm1, ymm2, ymmword ptr [rip+A512_W16]
    vpshufb ymm1, ymm1, ymmword ptr [rip+A512_SHUF]
    // 24 bytes in two stores: [a0..a11, b0..b3] then [b4..b11].
    vextracti128 xmm2, ymm1, 1
    vpslldq xmm3, xmm2, 12
    vpblendd xmm1, xmm1, xmm3, 8
    vmovdqu xmmword ptr [rsi], xmm1
    vpsrldq xmm2, xmm2, 4
    vmovq qword ptr [rsi+16], xmm2
    xor eax, eax
    vzeroupper
    ret

.La512_error:
    xor eax, eax
    mov qword ptr [rsi], rax
    mov qword ptr [rsi+8], rax
    mov qword ptr [rsi+16], rax
    mov eax, 1
    vzeroupper
    ret

    .section .rodata
    .align 32
A512_V65:.byte 0xbf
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

A512_V97:.byte 0x9f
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

A512_V48:.byte 0xd0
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

A512_V25:.byte 25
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

A512_V9: .byte 9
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




A512_VMINUS: .byte 45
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
A512_VUNDER: .byte 95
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
A512_D_LOWER: .byte 250
        .byte 250
        .byte 250
        .byte 250
        .byte 250
        .byte 250
        .byte 250
        .byte 250
        .byte 250
        .byte 250
        .byte 250
        .byte 250
        .byte 250
        .byte 250
        .byte 250
        .byte 250
        .byte 250
        .byte 250
        .byte 250
        .byte 250
        .byte 250
        .byte 250
        .byte 250
        .byte 250
        .byte 250
        .byte 250
        .byte 250
        .byte 250
        .byte 250
        .byte 250
        .byte 250
        .byte 250
A512_D_DIGIT: .byte 69
        .byte 69
        .byte 69
        .byte 69
        .byte 69
        .byte 69
        .byte 69
        .byte 69
        .byte 69
        .byte 69
        .byte 69
        .byte 69
        .byte 69
        .byte 69
        .byte 69
        .byte 69
        .byte 69
        .byte 69
        .byte 69
        .byte 69
        .byte 69
        .byte 69
        .byte 69
        .byte 69
        .byte 69
        .byte 69
        .byte 69
        .byte 69
        .byte 69
        .byte 69
        .byte 69
        .byte 69
A512_D_MINUS: .byte 82
        .byte 82
        .byte 82
        .byte 82
        .byte 82
        .byte 82
        .byte 82
        .byte 82
        .byte 82
        .byte 82
        .byte 82
        .byte 82
        .byte 82
        .byte 82
        .byte 82
        .byte 82
        .byte 82
        .byte 82
        .byte 82
        .byte 82
        .byte 82
        .byte 82
        .byte 82
        .byte 82
        .byte 82
        .byte 82
        .byte 82
        .byte 82
        .byte 82
        .byte 82
        .byte 82
        .byte 82
A512_D_UNDER: .byte 33
        .byte 33
        .byte 33
        .byte 33
        .byte 33
        .byte 33
        .byte 33
        .byte 33
        .byte 33
        .byte 33
        .byte 33
        .byte 33
        .byte 33
        .byte 33
        .byte 33
        .byte 33
        .byte 33
        .byte 33
        .byte 33
        .byte 33
        .byte 33
        .byte 33
        .byte 33
        .byte 33
        .byte 33
        .byte 33
        .byte 33
        .byte 33
        .byte 33
        .byte 33
        .byte 33
        .byte 33
A512_W8:
    .byte 64,1,64,1,64,1,64,1,64,1,64,1,64,1,64,1
    .byte 64,1,64,1,64,1,64,1,64,1,64,1,64,1,64,1
A512_W16:
    .word 4096,1,4096,1,4096,1,4096,1,4096,1,4096,1,4096,1,4096,1
A512_SHUF:
    .byte 2,1,0,6,5,4,10,9,8,14,13,12,128,128,128,128
    .byte 2,1,0,6,5,4,10,9,8,14,13,12,128,128,128,128
