//Characterization tests for the update-notice policy (Unit 2 gate
//P2-1): an inline check never raises the flyout beside its inline
//result; every other discovery path keeps the notice.
#include <cstdio>
#include "../app-core/UpdateNoticePolicy.h"

static int failures = 0, total = 0;
static void check(const bool& cond, const char* name) {
	total++;
	if (!cond) {
		failures++;
		printf("FAIL %s\n", name);
	}
}

int main() {
	check(updateNoticeForCheck(true) == UPDATE_NOTICE_INLINE_ONLY, "inline check is inline-only");
	check(updateNoticeForCheck(false) == UPDATE_NOTICE_ANNOUNCE, "background check announces");
	printf("%d/%d passed\n", total - failures, total);
	return failures ? 1 : 0;
}
