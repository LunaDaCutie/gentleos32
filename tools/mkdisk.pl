#!/usr/bin/env perl
#
# Copyright (c) 2026 luke8086
# Distributed under the terms of GPL-2 License.
#
# File: mkdisk.pl - Make bootable disk image
#

my %BOOT_FLAGS = (
    "no-menu"    => 1 << 0,
    "uart-debug" => 1 << 1,
);

sub slurp {
    my ($path) = @_;
    open(my $f, $path) or die "Cannot read $path\n";
    binmode $f;
    local $/;
    my $data = <$f>;
    close $f;
    return $data;
}

sub spit {
    my ($path, $data) = @_;
    open(my $f, ">", $path) or die "Cannot write $path: $!\n";
    binmode $f;
    print $f $data;
    close $f or die "Write error on $path\n";
}

sub main {
    my ($boot_path, $kernel_path, $disk_path, @flag_names) = @ARGV;
    die "Usage: mkdisk.pl <boot-bin> <kernel-bin> <disk-image> [flag ...]\n" unless defined $disk_path;

    my $boot_flags = 0;

    for my $name (@flag_names) {
        die "Unknown boot flag: $name\n" unless exists $BOOT_FLAGS{$name};
        $boot_flags |= $BOOT_FLAGS{$name};
    }

    my $kernel = slurp($kernel_path);
    my $kernel_sectors = int((length($kernel) + 511) / 512);
    my $kernel_padding = "\0" x ($kernel_sectors * 512 - length($kernel));

    my $boot = slurp($boot_path);
    my $boot_sectors = int((length($boot) + 511) / 512);
    my $boot_padding = "\0" x ($boot_sectors * 512 - length($boot));
    my $stage2_sectors = $boot_sectors - 1;

    # Stage 1 loads stage 2 before it knows the geometry, so it has to be in
    # the first track, of 18 sectors on a floppy
    die "Stage 2 is too big ($stage2_sectors sectors)\n" if 2 + $stage2_sectors > 18;

    substr($boot, 62, 2, pack("v", $stage2_sectors));
    substr($boot, 512, 2, pack("v", $kernel_sectors));
    substr($boot, 516, 2, pack("v", $boot_flags));

    my $stage1 = substr($boot, 0, 512);
    my $image = $stage1 . $boot . $boot_padding . $kernel . $kernel_padding;

    spit($disk_path, $image);
}

main();
