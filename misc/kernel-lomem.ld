OUTPUT_FORMAT(elf32-i386)
ENTRY(krn_link_start)

krn_link_start = 0x00010000;

SECTIONS {

    . = krn_link_start;

    krn_link_start = .;

    .text : {
        krn_link_text_start = .;
        KEEP(*(.entry))
        *(.text*)
    }
    krn_link_text_end = .;

    .data : {
        krn_link_data_start = .;
        *(.data*)
        *(.rodata*)
        *(.eh_frame)
    }
    krn_link_data_end = .;

    .empty : {
        *(.rel.*)
        *(.got*)
        *(.igot*)
        *(.plt*)
        *(.iplt*)
    }
    ASSERT(SIZEOF(.empty) == 0, "unexpected non-empty ELF sections")

    /* The boot loader puts the install buffer after this */
    ASSERT(krn_link_data_end <= 0x90000, "the kernel is too big for low memory")

    /* The empty data is above 1 MB, so low memory is only for what's loaded */
    . = 0x00100000;

    .bss : ALIGN(0x1000) {
        krn_link_bss_start = .;
        *(.bss*)
        *(COMMON)
    }
    . = ALIGN(0x10);
    krn_link_bss_end = .;

    krn_link_end = .;

    /* INITRD_DEST in boot/boot_c.c */
    ASSERT(krn_link_bss_end <= 0x140000, "the empty data overlaps the initrd")

    /DISCARD/ : {
        *(.comment)
        *(.note.GNU-stack)
        *(.note.gnu.property)
        *(.debug*)
    }

}
