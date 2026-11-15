# Developer shortcuts. The version always comes from VERSION in AutoCrop.lrplugin/Info.lua,
# so the tag, the changelog and what Lightroom shows cannot drift apart.

INFO    := AutoCrop.lrplugin/Info.lua
VERSION := $(shell python3 scripts/version.py)
TAG     := v$(VERSION)
REPO    := agiagoulas/film-scan-autocrop-lightroom

.PHONY: help version test build regress stress check-release release

help:
	@echo "make version        show the plug-in version ($(VERSION)) and the tag it would get ($(TAG))"
	@echo "make test           engine format, clippy and tests, Lua syntax check"
	@echo "make build          build the engine and dist/AutoCrop.lrplugin.zip"
	@echo "make regress        compare the engine with the accepted results on samples/"
	@echo "make stress         robustness test on synthetic border variants (needs numpy, Pillow)"
	@echo "make check-release  check that $(TAG) can be released (changes nothing)"
	@echo "make release        check, then create and push the tag $(TAG) (CI builds the release)"
	@echo "                    add YES=1 to skip the question"

version:
	@echo "plug-in version: $(VERSION)"
	@echo "release tag:     $(TAG)"

test:
	cd engine && cargo fmt --check && cargo clippy --release --all-targets -- -D warnings && cargo test --release
	@for f in AutoCrop.lrplugin/*.lua; do luajit -bl "$$f" >/dev/null || exit 1; done; echo "Lua syntax ok"

build:
	./scripts/build.sh

regress:
	python3 scripts/regress.py

stress:
	python3 scripts/stress_test.py --n 12

check-release:
	@python3 scripts/release_check.py $(VERSION)

release: check-release
	@if [ "$(YES)" != "1" ]; then \
	  printf "Create and push tag $(TAG) now? This starts the release build on GitHub. [y/N] "; \
	  read a; if [ "$$a" != "y" ]; then echo cancelled; exit 1; fi; \
	fi
	git tag -a "$(TAG)" -m "AutoCrop $(VERSION)"
	git push origin "$(TAG)"
	@echo "pushed $(TAG): watch https://github.com/$(REPO)/actions"
