PROJECT: EXOBOX
PHASE: 04
MISSION: PERMANENT ENGINEERING DOCUMENTATION,
AUDIT, KNOWLEDGE TRANSFER AND RECOVERY

============================================================
1. OBJECTIVE
============================================================

Create a permanent and evidence-based documentation
system for EXOBOX.

A future developer or AI coding agent must be able
to understand the project and resume development
without access to previous conversations.

Document all recoverable historical engineering work,
current implementation, completed corrections,
test results, unresolved issues, and future priorities.

Use professional Persian for explanations.

Keep source-code identifiers, commands, filenames,
database fields, error messages and technical statuses
in their original English form.

============================================================
2. EVIDENCE AND ACCURACY
============================================================

Base documentation on:

- Actual source code.
- Git history.
- Current working tree.
- Existing documentation.
- Verified database snapshots.
- Executed tests.
- Terminal outputs.
- QA reports.
- Engineering checkpoints.
- Available historical reports.

Classify information as:

VERIFIED
REPORTED
INFERRED
PARTIALLY VERIFIED
NOT VERIFIED
UNKNOWN
FAILED
BLOCKED

Never invent historical implementation details,
test results, database statistics, timestamps,
technical decisions, or previous behavior.

Clearly distinguish implemented functionality,
verified functionality, and planned functionality.

============================================================
3. REQUIRED DOCUMENTATION
============================================================

Create or update the following project documentation.

docs/
    README.md

    project/
        PROJECT_OVERVIEW.md
        PROJECT_HISTORY.md
        PROJECT_REQUIREMENTS.md
        PROJECT_CURRENT_STATE.md
        PROJECT_ROADMAP.md

    architecture/
        SYSTEM_ARCHITECTURE.md
        PROJECT_STRUCTURE.md
        MODULE_REFERENCE.md
        DATA_FLOW.md
        DEPENDENCIES.md
        ARCHITECTURE_DECISIONS.md

    database/
        DATABASE_OVERVIEW.md
        DATABASE_SCHEMA.md
        DATABASE_RELATIONSHIPS.md
        DATABASE_MIGRATIONS.md
        DATABASE_STATISTICS.md
        DATABASE_INTEGRITY.md
        DATABASE_BACKUP_AND_RESTORE.md

    scrapers/
        SCRAPER_ARCHITECTURE.md
        HEXDL.md
        FILM2MEDIA.md
        ZARDFILM.md
        SOURCE_INTEGRATION_GUIDE.md

    metadata/
        METADATA_PIPELINE.md
        IMDB_EXTRACTION.md
        AGE_RATINGS.md
        CONTENT_WARNINGS.md
        DOCUMENTARY_CLASSIFICATION.md

    media/
        MEDIA_PIPELINE.md
        POSTERS_AND_BANNERS.md
        TRAILER_PROCESSING.md
        MEDIA_VALIDATION.md
        DOWNLOAD_MANAGEMENT.md
        STORAGE_MANAGEMENT.md

    development/
        DEVELOPMENT_SETUP.md
        WINDOWS_ENVIRONMENT.md
        CONFIGURATION.md
        TROUBLESHOOTING.md

    qa/
        TESTING_GUIDE.md
        TEST_RESULTS.md
        BUG_REGISTER.md
        REGRESSION_TESTS.md
        KNOWN_ISSUES.md
        EXOBOX_CURRENT_STATE.md
        EXOBOX_AUTONOMOUS_TASK_QUEUE.md
        EXOBOX_PHASE_01_REPORT.md
        EXOBOX_PHASE_02_REPORT.md
        EXOBOX_PHASE_03_REPORT.md
        EXOBOX_PHASE_04_REPORT.md

    history/
        CHANGELOG.md
        FILE_CHANGE_HISTORY.md
        ENGINEERING_DECISIONS.md
        SESSION_HISTORY.md

    handover/
        AI_HANDOVER.md
        DEVELOPER_HANDOVER.md
        NEXT_ACTIONS.md
        RESUME_INSTRUCTIONS.md

Preserve useful existing documentation.

Adapt to existing project conventions where appropriate.

Avoid empty documents and redundant descriptions.

Use a central index containing working relative links.

============================================================
4. SOURCE CODE DOCUMENTATION
============================================================

For every significant project-owned module, document:

- Relative path.
- Purpose.
- Responsibilities.
- Main classes.
- Important functions.
- Inputs.
- Outputs.
- Dependencies.
- Database access.
- Filesystem access.
- Network access.
- Error handling.
- Relevant tests.
- Known limitations.

Trace actual application execution.

Create accurate Mermaid diagrams for:

- System architecture.
- Module relationships.
- Database relationships.
- Scraper workflow.
- Metadata pipeline.
- Media processing.
- Error handling.
- Storage availability.
- Complete catalog ingestion.

Separate planned architecture from implemented
architecture.

============================================================
5. DATABASE DOCUMENTATION
============================================================

Create a complete database dictionary.

For every application-owned table, document:

- Purpose.
- Columns.
- Types.
- Nullable properties.
- Default values.
- Primary keys.
- Foreign keys.
- Constraints.
- Indexes.
- Relationships.
- Relevant application modules.
- Read and update rules.

Document verified database identity, schema version,
journal mode, backup mechanism and migration behavior.

Document the findings regarding:

- The historical 16,215-title catalog.
- The five-title database.
- The historical 124-title discrepancy.
- Schema version inconsistencies.
- Historical metadata contamination.

Clearly record unresolved discrepancies.

============================================================
6. BUG REGISTER
============================================================

Assign stable identifiers to bugs.

Example:

EXO-BUG-0001
EXO-BUG-0002

For every bug, record:

- Unique ID.
- Title.
- Severity.
- Priority.
- Status.
- Discovery date when known.
- Affected modules.
- Affected files.
- Affected functions.
- Original behavior.
- Expected behavior.
- Reproduction steps.
- Input fixture.
- Observed failure.
- Root cause.
- Technical explanation.
- Implemented correction.
- Reason for the correction.
- Database impact.
- Existing user-data impact.
- Compatibility impact.
- Regression test identifier.
- Test command.
- Before-fix result.
- After-fix result.
- Remaining risks.
- Rollback procedure.
- Evidence references.

Do not mark an issue as verified without supporting
test evidence.

============================================================
7. CHANGE HISTORY
============================================================

For each recoverable engineering change, record:

- Change identifier.
- Timestamp and timezone when known.
- Related task ID.
- Related bug ID.
- Affected component.
- Changed files.
- New files.
- Removed files.
- Modified functions.
- Previous behavior when known.
- New behavior.
- Technical justification.
- Database implications.
- Dependency implications.
- Tests executed.
- Verification status.
- Git revision when available.
- Rollback instructions.

Preserve previous entries.

Distinguish historical changes, current working-tree
changes and changes performed in this session.

============================================================
8. TESTING DOCUMENTATION
============================================================

Document all important automated tests.

For each test, record:

- Test identifier.
- File.
- Function.
- Related feature.
- Related bug.
- Preconditions.
- Input.
- Expected result.
- Actual result.
- Execution command.
- Execution environment.
- Timestamp.
- Status.

Preserve historical baseline results separately.

Create a comparison between:

- Original reported baseline.
- Current primary-computer baseline.
- Before-fix tests.
- After-fix tests.
- Phase regression tests.
- Final integration results.

Clearly identify failed, skipped, unavailable,
mocked and unexecuted tests.

============================================================
9. AI HANDOVER
============================================================

Create a compact and comprehensive:

docs/handover/AI_HANDOVER.md

Include:

- Project identity.
- Business requirements.
- Technology stack.
- Current architecture.
- Important directories.
- Application entry points.
- Database identity.
- Supported sources.
- Extraction rules.
- Content safety requirements.
- Storage requirements.
- Completed work.
- Verified corrections.
- Remaining defects.
- Known limitations.
- Important decisions.
- Deferred features.
- Test commands.
- Latest actual results.
- Backup instructions.
- Next prioritized tasks.
- Recovery instructions.

Optimize this document for future AI context efficiency.

A future AI agent should be able to read it first
and determine where work should resume.

============================================================
10. DOCUMENTATION VALIDATION
============================================================

Verify:

- Relative links.
- Referenced files.
- Referenced classes.
- Referenced functions.
- Database table names.
- Database column names.
- Test identifiers.
- Available commands.
- Supported statistics.
- Consistency of bug statuses.
- Consistency of project status.
- Diagram accuracy.
- Absence of sensitive credentials.

Create:

docs/qa/DOCUMENTATION_AUDIT.md

Create a lightweight reusable documentation validation
script when practical.

Execute it and record actual results.

============================================================
11. PERMANENT DOCUMENTATION REQUIREMENT
============================================================

Documentation is a required part of every future
engineering task.

After each meaningful change:

- Update the bug register.
- Update the changelog.
- Update relevant technical documents.
- Record actual test results.
- Update the current project state.
- Update the task queue.
- Update next actions.

Avoid rewriting unchanged documents.

Preserve historical evidence.

Create:

docs/qa/EXOBOX_PHASE_04_REPORT.md

Provide the final documentation report in Persian.

Finish with one accurate status:

DOCUMENTATION VERIFIED
DOCUMENTATION PARTIALLY VERIFIED
DOCUMENTATION INCOMPLETE

BEGIN EXECUTION NOW.
