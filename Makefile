CC              := gcc
LD              := ld
NASM            := nasm
OBJCOPY         := objcopy

BASEDIR         := .
BUILDDIR        := $(BASEDIR)/build

KERNEL_HIMEM_ELF    := $(BUILDDIR)/kernel-himem.elf
KERNEL_HIMEM_BIN    := gentleos.bin
KERNEL_LOMEM_ELF    := $(BUILDDIR)/kernel-lomem.elf
KERNEL_LOMEM_BIN    := $(BUILDDIR)/kernel-lomem.bin

INITRD              := gentleos.rd

DISK_IMAGE      := gentleos32-disk.img
WEB_IMAGE       := gentleos32-web.img
WEB_PAGE        := gentleos32-web.html

# The disk image has to fit on a 1.44 MB floppy
FLOPPY_SIZE     := 1474560

KERNEL_HIMEM_LD := $(BASEDIR)/misc/kernel-himem.ld
KERNEL_LOMEM_LD := $(BASEDIR)/misc/kernel-lomem.ld

KERNEL_ASFLAGS  :=

KERNEL_CPPFLAGS :=
KERNEL_CFLAGS   := -std=c11 -m32 -march=i586 -O2 \
                   -ffreestanding -fno-stack-protector -fno-pic \
                   -Wall -Wextra -pedantic \
                   -I$(BASEDIR)/include \
                   $(KERNEL_CPPFLAGS)

KERNEL_LDFLAGS  := -m elf_i386 -nostdlib -z nodefaultlib \
                   -z noexecstack --no-warn-rwx-segments \
                   --orphan-handling=warn

KERNEL_SUBDIRS  := kernel
KERNEL_C_SRCS   := $(foreach d,$(KERNEL_SUBDIRS),$(wildcard $(d)/*.c))
KERNEL_S_SRCS   := $(foreach d,$(KERNEL_SUBDIRS),$(wildcard $(d)/*.s))
KERNEL_SRCS     := $(KERNEL_C_SRCS) $(KERNEL_S_SRCS)
KERNEL_OBJS     := $(patsubst %.c,$(BUILDDIR)/%.o,$(KERNEL_C_SRCS)) \
                   $(patsubst %.s,$(BUILDDIR)/%.o,$(KERNEL_S_SRCS))
KERNEL_DEPS     := $(KERNEL_OBJS:.o=.d)

# The Rust code, built with only Rust's core library for the Pentium
RUSTC           := rustc
RUST_TARGET     := i586-unknown-linux-gnu
RUST_SRCS       := $(shell find rust -name "*.rs") $(BUILDDIR)/data.rs
RUST_LIB        := $(BUILDDIR)/rust/libgentlers.a
RUST_FLAGS      := --edition 2021 --crate-type staticlib --crate-name gentlers \
                   --target $(RUST_TARGET) -C target-cpu=pentium \
                   -C opt-level=s -C panic=abort -C lto=fat -C codegen-units=1 \
                   -C relocation-model=static -C force-unwind-tables=no


BOOT_CFLAGS     := -std=c11 -m16 -march=i586 -Os \
                   -ffreestanding -fno-stack-protector -fno-pic \
                   -fno-asynchronous-unwind-tables \
                   -Wall -Wextra -pedantic \
                   -I$(BASEDIR)/include

BOOT_LDFLAGS    := -m elf_i386 -nostdlib -z nodefaultlib \
                   -z noexecstack --no-warn-rwx-segments \
                   --orphan-handling=warn

BOOT_SUBDIRS    := boot
BOOT_LD         := misc/boot.ld
BOOT_OBJS       := $(BUILDDIR)/boot/boot_a.o $(BUILDDIR)/boot/boot_c.o
BOOT_DEPS       := $(BOOT_OBJS:.o=.d)
BOOT_ELF        := $(BUILDDIR)/boot/boot.elf
BOOT_BIN        := $(BUILDDIR)/boot.bin

OBJDIRS := $(addprefix $(BUILDDIR)/,$(KERNEL_SUBDIRS)) \
           $(addprefix $(BUILDDIR)/,$(BOOT_SUBDIRS))

all: disks

disks: $(KERNEL_HIMEM_BIN) $(KERNEL_LOMEM_BIN) $(BOOT_BIN)
	./tools/mkdisk.pl $(BOOT_BIN) $(KERNEL_LOMEM_BIN) $(DISK_IMAGE)
	./tools/mkinitrd.py -a -d $(DISK_IMAGE)
	@size=$$(wc -c < $(DISK_IMAGE)); \
	if [ $$size -gt $(FLOPPY_SIZE) ]; then \
	    echo "error: $(DISK_IMAGE) is $$size bytes, more than a 1.44 MB floppy ($(FLOPPY_SIZE))"; \
	    exit 1; \
	fi; \
	echo "$(DISK_IMAGE): $$size of $(FLOPPY_SIZE) bytes ($$((size * 100 / $(FLOPPY_SIZE)))% of a floppy)"

	./tools/mkinitrd.py -a -o $(INITRD)

	./tools/mkdisk.pl $(BOOT_BIN) $(KERNEL_LOMEM_BIN) $(WEB_IMAGE) no-menu uart-debug
	./tools/mkinitrd.py -a -d $(WEB_IMAGE) -p
	./tools/mkweb.py $(WEB_IMAGE) $(WEB_PAGE)

# Count the code by language, into README.md and docs/languages.svg
languages:
	python3 ./tools/langstats.py

clean:
	rm -rf $(BUILDDIR) $(KERNEL_HIMEM_BIN) $(INITRD) $(DISK_IMAGE) $(WEB_IMAGE) $(WEB_PAGE)

$(OBJDIRS):
	@mkdir -p $@

$(KERNEL_HIMEM_ELF): $(KERNEL_OBJS) $(RUST_LIB) $(KERNEL_HIMEM_LD)
	$(LD) $(KERNEL_LDFLAGS) -T$(KERNEL_HIMEM_LD) $(KERNEL_OBJS) $(RUST_LIB) -o $@

$(KERNEL_LOMEM_ELF): $(KERNEL_OBJS) $(RUST_LIB) $(KERNEL_LOMEM_LD)
	$(LD) $(KERNEL_LDFLAGS) -T$(KERNEL_LOMEM_LD) $(KERNEL_OBJS) $(RUST_LIB) -o $@

$(RUST_LIB): $(RUST_SRCS)
	@mkdir -p $(dir $@)
	$(RUSTC) $(RUST_FLAGS) -o $@ rust/lib.rs

$(KERNEL_HIMEM_BIN): $(KERNEL_HIMEM_ELF)
	$(OBJCOPY) -O binary $< $@

$(KERNEL_LOMEM_BIN): $(KERNEL_LOMEM_ELF)
	$(OBJCOPY) -O binary $< $@

ALWAYS_REBUILD:

# Rewritten only when the assets change, so Rust isn't always rebuilt
$(BUILDDIR)/data.rs: ALWAYS_REBUILD | $(OBJDIRS)
	python3 ./tools/mkdata.py

$(BUILDDIR)/%.o: %.c | $(OBJDIRS)
	$(CC) $(KERNEL_CFLAGS) -MMD -MP -c $< -o $@

$(BUILDDIR)/%.o: %.s | $(OBJDIRS)
	$(NASM) $(KERNEL_ASFLAGS) -f elf32 $< -o $@

$(BUILDDIR)/boot/boot_c.o: boot/boot_c.c | $(OBJDIRS)
	$(CC) $(BOOT_CFLAGS) -MMD -MP -c $< -o $@

$(BOOT_ELF): $(BOOT_OBJS) $(BOOT_LD)
	$(LD) $(BOOT_LDFLAGS) -T$(BOOT_LD) $(BOOT_OBJS) -o $@

$(BOOT_BIN): $(BOOT_ELF)
	$(OBJCOPY) -O binary $< $@

print:
	@echo "KERNEL_SUBDIRS=$(KERNEL_SUBDIRS)"
	@echo "KERNEL_SRCS=$(KERNEL_SRCS)"
	@echo "KERNEL_OBJS=$(KERNEL_OBJS)"

.PHONY: all clean kernel print check-config languages

# Include auto-generated dependency files if they exist
-include $(KERNEL_DEPS) $(BOOT_DEPS)
