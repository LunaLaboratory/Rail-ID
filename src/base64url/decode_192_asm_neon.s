// aarch64 NEON 192-bit Base64URL decode kernel (v5.x asm experiment).
//
// AAPCS64: x0 = input (32 characters), x1 = output (24 bytes).
// Returns 0 on success, 1 on an invalid character (output zeroed).
// NEON is baseline on aarch64, so no runtime feature check is needed.
    .text
    .p2align 5
    .globl railid_decode_192_neon_asm

// Map eight characters to eight sextets.
// \in: characters, \out: sextets (must not be v8-v15 or v28-v31).
    .macro map8 in, out
    sub     v8.8b, \in\().8b, v16.8b        // upper = c - 'A'
    cmhs    v9.8b, v19.8b, v8.8b            // upper <= 25
    sub     v10.8b, \in\().8b, v17.8b       // lower = c - 'a'
    cmhs    v11.8b, v19.8b, v10.8b          // lower <= 25
    sub     v12.8b, \in\().8b, v18.8b       // digit = c - '0'
    cmhs    v13.8b, v20.8b, v12.8b          // digit <= 9
    cmeq    v14.8b, \in\().8b, v25.8b       // c == '-'
    cmeq    v15.8b, \in\().8b, v26.8b       // c == '_'
    orr     v30.8b, v9.8b, v11.8b
    orr     v31.8b, v13.8b, v14.8b
    orr     v30.8b, v30.8b, v31.8b
    orr     v30.8b, v30.8b, v15.8b
    mvn     v31.8b, v30.8b
    orr     v28.8b, v28.8b, v31.8b          // accumulate invalid lanes
    add     v31.8b, v10.8b, v21.8b          // lower + 26
    bsl     v11.8b, v31.8b, v8.8b           // lower_ok ? lower+26 : upper
    add     v31.8b, v12.8b, v22.8b          // digit + 52
    bsl     v13.8b, v31.8b, v11.8b          // digit_ok ? digit+52 : value
    bsl     v14.8b, v23.8b, v13.8b          // minus ? 62 : value
    bsl     v15.8b, v24.8b, v14.8b          // underscore ? 63 : value
    mov     \out\().8b, v15.8b
    .endm

railid_decode_192_neon_asm:
    // AAPCS64: v8-v15 (d8-d15) are callee-saved; the macro uses them as temps.
    stp     d8, d9, [sp, #-64]!
    stp     d10, d11, [sp, #16]
    stp     d12, d13, [sp, #32]
    stp     d14, d15, [sp, #48]
    ld4     {{v0.8b, v1.8b, v2.8b, v3.8b}}, [x0]

    movi    v16.8b, #65                     // 'A'
    movi    v17.8b, #97                     // 'a'
    movi    v18.8b, #48                     // '0'
    movi    v19.8b, #25
    movi    v20.8b, #9
    movi    v21.8b, #26
    movi    v22.8b, #52
    movi    v23.8b, #62
    movi    v24.8b, #63
    movi    v25.8b, #45                     // '-'
    movi    v26.8b, #95                     // '_'
    eor     v28.16b, v28.16b, v28.16b

    map8    v0, v4
    map8    v1, v5
    map8    v2, v6
    map8    v3, v7

    umaxv   b8, v28.8b
    umov    w2, v8.b[0]
    cbnz    w2, .Lneon_error

    shl     v8.8b, v4.8b, #2
    ushr    v9.8b, v5.8b, #4
    orr     v8.8b, v8.8b, v9.8b
    shl     v9.8b, v5.8b, #4
    ushr    v10.8b, v6.8b, #2
    orr     v9.8b, v9.8b, v10.8b
    shl     v10.8b, v6.8b, #6
    orr     v10.8b, v10.8b, v7.8b
    st3     {{v8.8b, v9.8b, v10.8b}}, [x1]

    ldp     d10, d11, [sp, #16]
    ldp     d12, d13, [sp, #32]
    ldp     d14, d15, [sp, #48]
    ldp     d8, d9, [sp], #64
    mov     w0, #0
    ret

.Lneon_error:
    stp     xzr, xzr, [x1]
    str     xzr, [x1, #16]
    ldp     d10, d11, [sp, #16]
    ldp     d12, d13, [sp, #32]
    ldp     d14, d15, [sp, #48]
    ldp     d8, d9, [sp], #64
    mov     w0, #1
    ret
