/*
 * Vekotia kernel linker script.
 *
 * The kernel is linked in the top 2 GiB of the address space (see
 * libs/bootinfo/src/layout.rs). Each segment starts on a page boundary so
 * that the bootloader can map it with its own permissions.
 */

ENTRY(_start)

KERNEL_BASE = 0xffffffff80000000;

PHDRS
{
    text   PT_LOAD FLAGS(5); /* R-X */
    rodata PT_LOAD FLAGS(4); /* R-- */
    data   PT_LOAD FLAGS(6); /* RW- */
}

SECTIONS
{
    . = KERNEL_BASE;
    __kernel_start = .;

    .text : ALIGN(4K)
    {
        __text_start = .;
        *(.text .text.*)
        __text_end = .;
    } :text

    .rodata : ALIGN(4K)
    {
        __rodata_start = .;
        *(.rodata .rodata.*)
        *(.got .got.*)
        __rodata_end = .;
    } :rodata

    /* Descriptors registered with the `ktest!` macro. */
    .ktest : ALIGN(8)
    {
        __ktest_start = .;
        KEEP(*(.ktest))
        __ktest_end = .;
    } :rodata

    .data : ALIGN(4K)
    {
        __data_start = .;
        *(.data .data.*)
        *(.data.rel.ro .data.rel.ro.*)
    } :data

    .bss : ALIGN(16)
    {
        *(.bss .bss.*)
        *(COMMON)
        . = ALIGN(4K);
        __data_end = .;
    } :data

    __kernel_end = .;

    /DISCARD/ :
    {
        *(.eh_frame .eh_frame_hdr)
        *(.note .note.*)
        *(.comment)
    }
}
