# Handy targets. `make ship` publishes the change: push to origin and github,
# then deploy the relay and the project page, and the second relay when one
# is configured.
#
# HOST and USER (the deploy host and SSH user) come from a git-ignored
# local.mk, or from the command line: make ship HOST=example.com USER=admin
# DEMO_HOST and DEMO_ID add a second relay on that host, e.g.
# DEMO_HOST=demo.example.com DEMO_ID=demo; unset, no second relay is
# deployed. DEMO_ARGS is passed on to deploy-relay.sh: open-invites, the
# default, has that relay's front page hand out invites; empty leaves it
# off.
-include local.mk

GITHUB ?= git@github.com:qxphq/qxp.git
DEMO_ID ?= demo
DEMO_ARGS ?= open-invites

.PHONY: ship push deploy deploy-demo
ship: push deploy deploy-demo

# origin is this one; github is added on first use if it is missing.
push:
	git push origin
	@git remote get-url github >/dev/null 2>&1 || git remote add github $(GITHUB)
	git push github

deploy:
	@[ -n "$(HOST)" ] && [ -n "$(USER)" ] || { echo "set HOST and USER in local.mk or on the command line" >&2; exit 2; }
	scripts/deploy-relay.sh $(HOST) $(USER)
	scripts/deploy-about.sh $(HOST) $(USER)

deploy-demo:
	@if [ -z "$(DEMO_HOST)" ]; then echo "no demo relay: set DEMO_HOST (and DEMO_ID) in local.mk to deploy one"; exit 0; fi; \
	 [ -n "$(USER)" ] || { echo "set USER in local.mk or on the command line" >&2; exit 2; }; \
	 scripts/deploy-relay.sh $(DEMO_HOST) $(USER) $(DEMO_ID) $(DEMO_ARGS)
