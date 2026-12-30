# Handy targets. `make ship` publishes the change: push to origin and github,
# then deploy the relay and the project page.
#
# HOST and USER (the deploy host and SSH user) come from a git-ignored
# local.mk, or from the command line: make ship HOST=example.com USER=admin
# ID and ARGS are passed on to deploy-relay.sh: a relay id runs another relay
# on that host beside its main one, and open-invites has its front page hand
# out invites ((empty ID) and (empty ARGS) are the main relay, invites off).
# There is no second host here: run `make deploy-relay` once per host.
-include local.mk

GITHUB ?= git@github.com:qxphq/qxp.git
ID ?=
ARGS ?=

.PHONY: ship push deploy deploy-relay deploy-about
ship: push deploy

# origin is this one; github is added on first use if it is missing.
push:
	git push origin
	@git remote get-url github >/dev/null 2>&1 || git remote add github $(GITHUB)
	git push github

deploy: deploy-relay deploy-about

deploy-relay:
	@[ -n "$(HOST)" ] && [ -n "$(USER)" ] || { echo "set HOST and USER in local.mk or on the command line" >&2; exit 2; }
	scripts/deploy-relay.sh $(HOST) $(USER) $(ID) $(ARGS)

deploy-about:
	@[ -n "$(HOST)" ] && [ -n "$(USER)" ] || { echo "set HOST and USER in local.mk or on the command line" >&2; exit 2; }
	scripts/deploy-about.sh $(HOST) $(USER)
