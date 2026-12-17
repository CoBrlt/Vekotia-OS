/*
 * Linker script of Vekotia user programs.
 *
 * Programs are static executables linked at USER_IMAGE_BASE (see
 * libs/abi). Each segment starts on a page boundary, as the kernel's
 * loader requires, so that it gets its own permissions.
 */

ENTRY(_start)

PHDRS
{
    text   PT_LOAD FLAGS(5); /* R-X */
    rodata PT_LOAD FLAGS(4); /* R-- */
    data   PT_LOAD FLAGS(6); /* RW- */
}

SECTIONS
{
    . = 0x400000;

    .text :
    {
        *(.text .text.*)
    } :text

    . = ALIGN(4K);
    .rodata :
    {
        *(.rodata .rodata.*)
        *(.got .got.*)
    } :rodata

    /* Aligning the location counter rather than `.data` keeps the data
     * segment page aligned even when `.data` is empty. */
    . = ALIGN(4K);
    .data :
    {
        *(.data .data.*)
        *(.data.rel.ro .data.rel.ro.*)
    } :data

    .bss : ALIGN(16)
    {
        *(.bss .bss.*)
        *(COMMON)
    } :data

    /DISCARD/ :
    {
        *(.eh_frame .eh_frame_hdr)
        *(.note .note.*)
        *(.comment)
    }
}
