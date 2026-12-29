# Handy targets. `make ship` publishes the change: push to origin and github,
# then deploy the relay and the project page.
#
# HOST and USER (the deploy host and SSH user) come from a git-ignored
# local.mk, or from the command line: make ship HOST=example.com USER=admin
-include local.mk

GITHUB ?= git@github.com:qxphq/qxp.git

.PHONY: ship push deploy
ship: push deploy

# origin is this one; github is added on first use if it is missing.
push:
	git push origin
	@git remote get-url github >/dev/null 2>&1 || git remote add github $(GITHUB)
	git push github

deploy:
	@[ -n "$(HOST)" ] && [ -n "$(USER)" ] || { echo "set HOST and USER in local.mk or on the command line" >&2; exit 2; }
	scripts/deploy-relay.sh $(HOST) $(USER)
	scripts/deploy-about.sh $(HOST) $(USER)
