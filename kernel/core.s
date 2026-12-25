;
; Copyright (c) 2014-2026 luke8086
; Distributed under the terms of GPL-2 License
;
; File: core.s - Main entry point, setup of the core structures
;

extern krn_main
extern krn_intr_handle
extern krn_core_mboot_info
extern krn_link_start
extern krn_link_data_end
extern krn_link_bss_start
extern krn_link_bss_end

[bits 32]
[cpu 386]

;;
;; Main entry point with multiboot header
;;

[section .entry]

    jmp krn_core_asm_main


MBOOT_FLAGS equ 0x10007  ; page align & mem info & video mode & a.out kludge
MBOOT_MAGIC equ 0x1BADB002
MBOOT_CKSUM equ -(MBOOT_MAGIC + MBOOT_FLAGS)

align 4
global krn_core_mboot_header:data
krn_core_mboot_header:
    dd MBOOT_MAGIC
    dd MBOOT_FLAGS
    dd MBOOT_CKSUM
    dd krn_core_mboot_header    ; header_addr
    dd krn_link_start           ; load_addr
    dd krn_link_data_end        ; load_end_addr
    dd krn_link_bss_end         ; bss_end_addr
    dd krn_link_start           ; entry_addr
    dd 0, 0, 0, 8               ; video mode: type, width, height, depth


global krn_core_asm_main:function
krn_core_asm_main:
    cli
    cld

    ; The BSS and the stack are above 1 MB, so A20 has to be on first.
    ; No stack yet: a20_test returns to EBP. EBX has the info structure.
    mov  ebp, .a20_1
    jmp  .a20_test
.a20_1:
    je   .a20_on

    ; Try the fast A20 gate
    in   al, 0x92
    test al, 0x02
    jnz  .a20_kbd
    or   al, 0x02
    and  al, 0xfe
    out  0x92, al
    mov  ebp, .a20_2
    jmp  .a20_test
.a20_2:
    je   .a20_on

    ; Try the keyboard controller: read its output port, set the A20 bit
.a20_kbd:
    mov  ebp, .kbd_1
    mov  ah, 0xad               ; Disable the keyboard
    jmp  .kbd_cmd
.kbd_1:
    mov  ebp, .kbd_2
    mov  ah, 0xd0               ; Read the output port
    jmp  .kbd_cmd
.kbd_2:
    mov  ecx, 0x100000
.kbd_read:
    in   al, 0x64
    test al, 0x01
    jnz  .kbd_got
    dec  ecx
    jnz  .kbd_read
.kbd_got:
    in   al, 0x60
    mov  dl, al
    or   dl, 0x03               ; A20, and not in reset
    mov  ebp, .kbd_3
    mov  ah, 0xd1               ; Write the output port
    jmp  .kbd_cmd
.kbd_3:
    mov  ecx, 0x100000
.kbd_wait:
    in   al, 0x64
    test al, 0x02
    jz   .kbd_write
    dec  ecx
    jnz  .kbd_wait
.kbd_write:
    mov  al, dl
    out  0x60, al
    mov  ebp, .kbd_4
    mov  ah, 0xae               ; Enable the keyboard
    jmp  .kbd_cmd
.kbd_4:

    ; It can take a moment
    mov  esi, 0x10000
    mov  ebp, .a20_3
.a20_again:
    jmp  .a20_test
.a20_3:
    je   .a20_on
    dec  esi
    jnz  .a20_again

    ; There's no way to go on, say so if the screen shows text
    mov  dword [0xb8000], 0x4f324f41    ; "A2"
    mov  dword [0xb8004], 0x4f214f30    ; "0!"
.halt:
    hlt
    jmp  .halt

    ; Send the command AH to the keyboard controller, return to EBP
.kbd_cmd:
    mov  ecx, 0x100000
.kbd_cmd_wait:
    in   al, 0x64
    test al, 0x02
    jz   .kbd_cmd_send
    dec  ecx
    jnz  .kbd_cmd_wait
.kbd_cmd_send:
    mov  al, ah
    out  0x64, al
    jmp  ebp

    ; ZF is set if A20 is on: with it off, both addresses are the same
.a20_test:
    mov  cl, [0x500]
    mov  ch, [0x100500]
    mov  byte [0x500], 0xff
    mov  byte [0x100500], 0x00
    mov  al, [0x500]
    mov  [0x100500], ch
    mov  [0x500], cl
    cmp  al, 0xff
    jmp  ebp

.a20_on:
    ; Clear BSS memory
    mov  edi, krn_link_bss_start
    mov  ecx, krn_link_bss_end
    sub  ecx, edi
    shr  ecx, 2
    xor  eax, eax
    cld
    rep stosd

    ; Initialize stack
    mov  esp, krn_core_stack_end
    mov  ebp, esp

    ; Save pointer to the info structure
    mov [krn_core_mboot_info], ebx

    ; Load GDT
    call krn_core_gdt_load

    ; Jump to C code (stack pointer is already aligned)
    jmp krn_main


;;
;; Stack
;;

[section .bss]

align 16
krn_core_stack:
  resb 0x10000
global krn_core_stack_end:data
krn_core_stack_end:


;;
;; Global Descriptor Table
;;

[section .text]

global krn_core_gdt_load:function
krn_core_gdt_load:
    lgdt [krn_core_gdt_pointer]
    mov ax, (0x02 << 3)
    mov ds, ax
    mov es, ax
    mov fs, ax
    mov gs, ax
    mov ss, ax
    jmp 0x08:.flush_gdt
.flush_gdt:
    ret


[section .rodata]

align 16
global krn_core_gdt_descriptors:data
krn_core_gdt_descriptors:
    ; Null segment
    dw 0x00       ; segment limit[15:0]
    dw 0x00       ; base addr[15:0]
    db 0x00       ; base addr[23:16]
    db 00000000b  ; P, DPL, S, type
    db 00000000b  ; G, DB, _, AVL, segment limit[19:16]
    db 0x00       ; base addr[31:24]

    ; Code segment
    dw 0xFFFF     ; segment limit[15:0]
    dw 0x0000     ; base addr[15:0]
    db 0x00       ; base addr[23:16]
    db 10011010b  ; P, DPL, 1, 1, C, R, A
    db 11001111b  ; G, D, L, AVL, segment limit[19:16]
    db 0x00       ; base addr[31:24]

    ; Data segment
    dw 0xFFFF     ; segment limit[15:0]
    dw 0x00       ; base addr[15:0]
    db 0x00       ; base addr[23:16]
    db 10010010b  ; P, DPL, 1, 0, E, W, A
    db 11001111b  ; G, B, _, AVL, segment limit[19:16]
    db 0x00       ; base addr[31:24]

global krn_core_gdt_pointer:data
krn_core_gdt_pointer:
    dw (3 * 8 - 1)      ; limit (3 descriptors * 8 bytes - 1)
    dd krn_core_gdt_descriptors  ; base (pointer to the GDT)


;;
;; Interrupt Descriptor Table
;;

; 32 exceptions, 16 hw interrupts, 16 system interrupts
%define INTR_COUNT 64

[section .bss]

align 16
global krn_core_idt:data
krn_core_idt:
    resq INTR_COUNT


[section .rodata]

global krn_core_idt_pointer:data
krn_core_idt_pointer:
  dw (INTR_COUNT * 8 - 1)   ; limit (INTR_COUNT descriptors * 8 bytes - 1)
  dd krn_core_idt           ; base (pointer to the IDT)


;;
;; Interrupt Service Routines
;;

[section .text]

;
; Build an interrupt service routine
;
; Since ISRs don't receive the interrupt number, we define every ISR
; separately with the interrupt number hardcoded, using a macro.
;
%macro build_isr 1
krn_core_isr_%1:
    ; If interrupt doesn't contain error code, push dummy code
    %if !(%1 == 8 || (%1 >= 10 && %1 <= 14) || %1 == 17 || %1 == 30)
        push dword 0
    %endif

    ; Push interrupt number
    push dword %1

    ; Preserve general-purpose registers
    pusha

    ; Call interrupt handler in C
    push esp
    call krn_intr_handle
    add esp, 4

    ; If interrupt comes from PIC 1, send end-of-interrupt to PIC 1
    %if %1 >= 0x20 && %1 < 0x28
        mov al, 0x20
        out 0x20, al
    %endif

    ; If interrupt comes from PIC 2, send end-of-interrupt to PIC 1 and PIC 2
    %if %1 >= 0x28 && %1 < 0x30
        mov al, 0x20
        out 0x20, al
        out 0xa0, al
    %endif

    ; Restore general-purpose registers
    popa

    ; Pop interrupt number and error code and return
    add esp, 8
    iret
%endmacro

;
; Generate all ISRs
;
%assign i 0
%rep 64
    build_isr i
    %assign i i+1
%endrep


[section .rodata]

global krn_core_isr_pointers:data
krn_core_isr_pointers:

%assign i 0
%rep INTR_COUNT
    dd krn_core_isr_%[i]
%assign i i+1
%endrep
