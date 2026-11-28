# Vellum build and installation rules.
# Override PREFIX for system installs and DESTDIR for staged packages.

VERSION := $(shell sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
BIN := vellum
TARGET_RELEASE := target/release/$(BIN)
ARCHIVE_NAME := $(BIN)-$(VERSION)-x86_64-unknown-linux-gnu.tar.gz
ARCHIVE := dist/$(ARCHIVE_NAME)
CHECKSUM := $(ARCHIVE).sha256
STAGE := dist/$(ARCHIVE_NAME:.tar.gz=)

PREFIX ?= /usr/local
DESTDIR ?=
BINDIR = $(DESTDIR)$(PREFIX)/bin
MANDIR = $(DESTDIR)$(PREFIX)/share/man/man1
LICENSEDIR = $(DESTDIR)$(PREFIX)/share/licenses/$(BIN)

CARGO ?= cargo
INSTALL ?= install

.PHONY: all build build-release test fmt-check lint install uninstall \
	user-install dist release-artifacts clean help

all: build

build:
	$(CARGO) build

build-release:
	$(CARGO) build --release

fmt-check:
	$(CARGO) fmt --check

lint:
	$(CARGO) clippy --all-targets --all-features -- -D warnings

test: fmt-check lint
	$(CARGO) test

$(TARGET_RELEASE): build-release

install: $(TARGET_RELEASE)
	$(INSTALL) -d "$(BINDIR)" "$(MANDIR)" "$(LICENSEDIR)"
	$(INSTALL) -m 755 "$(TARGET_RELEASE)" "$(BINDIR)/$(BIN)"
	$(INSTALL) -m 644 docs/vellum.1 "$(MANDIR)/vellum.1"
	$(INSTALL) -m 644 LICENSE "$(LICENSEDIR)/LICENSE"
	$(INSTALL) -m 644 README.md "$(LICENSEDIR)/README.md"

uninstall:
	rm -f "$(BINDIR)/$(BIN)" "$(MANDIR)/vellum.1"
	rm -rf "$(LICENSEDIR)"

user-install: PREFIX = $(HOME)/.local
user-install: install
	@echo "Installed $(HOME)/.local/bin/$(BIN); add it to PATH if needed."

$(ARCHIVE): $(TARGET_RELEASE)
	rm -rf "$(STAGE)" "$(ARCHIVE)"
	mkdir -p "$(STAGE)" dist
	cp "$(TARGET_RELEASE)" "$(STAGE)/$(BIN)"
	cp README.md CHANGELOG.md LICENSE docs/RELEASE_NOTES.md docs/vellum.1 \
		docs/config.example.toml "$(STAGE)/"
	chmod 755 "$(STAGE)" "$(STAGE)/$(BIN)"
	chmod 644 "$(STAGE)/README.md" "$(STAGE)/CHANGELOG.md" "$(STAGE)/LICENSE" \
		"$(STAGE)/RELEASE_NOTES.md" "$(STAGE)/vellum.1" "$(STAGE)/config.example.toml"
	tar --sort=name --mtime='UTC 1970-01-01' --owner=0 --group=0 \
		--numeric-owner -cf - -C dist "$(notdir $(STAGE))" | gzip -n > "$(ARCHIVE)"
	rm -rf "$(STAGE)"

$(CHECKSUM): $(ARCHIVE)
	(cd dist && sha256sum "$(ARCHIVE_NAME)" > "$(ARCHIVE_NAME).sha256")

dist release-artifacts: $(CHECKSUM)

clean:
	$(CARGO) clean
	rm -rf dist

help:
	@echo "Targets: build build-release test fmt-check lint install uninstall"
	@echo "         user-install dist release-artifacts clean help"
	@echo "Variables: PREFIX=$(PREFIX) DESTDIR=$(DESTDIR) VERSION=$(VERSION)"
