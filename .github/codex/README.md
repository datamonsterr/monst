# Codex acceptance review

GitHub runs this follow-up only after its workflow file is present on the default branch. A successful `pull_request` run of `CI` can trigger it once the change is merged there. Both jobs use the default-branch commit supplied by `workflow_run`. [GitHub's `workflow_run` documentation](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#workflow_run)

The review snapshot uses the event's single same-repository PR association. The associated head must match the CI run's head, and both associated revisions must match the live PR. If the association is missing, ambiguous, or stale, the follow-up skips the review. GitHub's run-to-PR association can change over time, so the snapshot identifies the base Codex examines. The CI-tested base SHA remains unverified. Codex reads the snapshot's Git objects from the trusted checkout.

The publisher checks the open PR's head and base refs and SHAs again immediately before submitting. GitHub accepts the head commit in the review request, leaving a possible race if the PR changes between the final lookup and submission. [GitHub's create-review API](https://docs.github.com/en/rest/pulls/reviews#create-a-review-for-a-pull-request)

Set `MONST_CODEX_REVIEW=true` and configure `OPENAI_API_KEY` to enable review comments. An absent key is reported as a skip. The key also needs available API budget. A provider failure, including exhausted budget, leaves no review to publish. Local tests exercise the workflow contract and review inputs. A live model-backed run on GitHub remains unverified and requires the default-branch workflow and funded API access.

Approvals require `MONST_CODEX_APPROVALS=true`, a clean review of a non-draft PR, and any applicable successful browser or native UI checks. GitHub's repository settings must also permit Actions to approve pull requests. When GitHub denies an approval with HTTP 403, the publisher checks that the PR is still current and submits a review comment instead.
