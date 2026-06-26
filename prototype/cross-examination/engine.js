/**
 * Cross-Examination prototype — client-side mirror of flywheel critique pass
 * (`core/flywheel/src/synthesize.rs`) + inter-agent comms design
 * (`.paul/analysis/inter-agent-comms/DESIGN-2026-06-20-cross-examination-comms.md`).
 *
 * RED stub: p0 (builder) implements until `app/src/cross-examination.contract.test.js` passes.
 * Runnable self-check: `node prototype/cross-examination/engine.js`
 */

/** @typedef {'scout'|'reviewer'|'security'|'performance'|'tester'|'builder'|'coordinator'} AgentRole */
/** @typedef {'info'|'minor'|'major'|'block'} Severity */
/** @typedef {'security'|'perf'|'tests'|'contract'|'correctness'|'style'|'simplify'|'context'} CritiqueDomain */
/** @typedef {'pass'|'hold'|'reject'} BridgeVerdict */
/** @typedef {'FINDING'|'QUESTION'|'CRITIQUE'|'COUNTER'} MsgKind */

export const CRITIQUE_ROUND_CAP = 0;
export const CRITIQUE_REMEDIATE_CAP = 0;

export const SEVERITY_ORDER = ['info', 'minor', 'major', 'block'];

export const BLOCKING_DOMAINS = new Set(['security', 'contract', 'tests', 'correctness']);

/** @param {AgentRole} role @param {Severity} severity @returns {Severity} */
export function clampSeverityForRole(role, severity) {
  void role;
  return severity;
}

/** @param {string} s @returns {string} */
export function neutralizeFenceTokens(s) {
  return s;
}

/** @param {string} s @returns {string} */
export function fenceOneLine(s) {
  return s;
}

/**
 * @param {AgentRole} postingRole
 * @param {Severity} clampedSeverity
 * @param {{ domain: CritiqueDomain, claim: string, loc?: string|null, remediation?: string|null }} finding
 * @returns {string}
 */
export function renderPeerCritique(postingRole, clampedSeverity, finding) {
  void postingRole;
  void clampedSeverity;
  void finding;
  return '';
}

/** @param {CritiqueDomain} domain @returns {AgentRole} */
export function roleForDomain(domain) {
  void domain;
  return 'scout';
}

/** @param {CritiqueDomain} domain @returns {boolean} */
export function domainCanBlock(domain) {
  void domain;
  return false;
}

/** @param {Severity} severity @returns {boolean} */
export function severityForcesRevision(severity) {
  void severity;
  return false;
}

/**
 * @param {BridgeVerdict} baseVerdict
 * @param {Array<{ domain: CritiqueDomain, severity: Severity, claim: string, loc?: string|null, remediation?: string|null, in_domain?: boolean }>} findings
 * @returns {{ verdict: BridgeVerdict, reason: string|null }}
 */
export function critiqueVerdictDowngrade(baseVerdict, findings) {
  void findings;
  return { verdict: baseVerdict, reason: null };
}

/**
 * @param {string} jsonText
 * @returns {Array<{ domain: CritiqueDomain, severity: Severity, claim: string, loc?: string|null, remediation?: string|null, in_domain?: boolean }>}
 */
export function parseFindings(jsonText) {
  void jsonText;
  return [];
}

/**
 * @param {object} msg
 * @param {{ roundCap?: number }} [opts]
 * @returns {{ ok: true } | { ok: false, code: string, message: string }}
 */
export function validateCritiqueMsg(msg, opts = {}) {
  void msg;
  void opts;
  return { ok: true };
}

/**
 * @param {Array<{ role: AgentRole, finding: object }>} taggedFindings
 * @returns {{ mustFix: object[], advisory: object[], needsHuman: boolean }}
 */
export function adjudicateFindings(taggedFindings) {
  void taggedFindings;
  return { mustFix: [], advisory: [], needsHuman: false };
}

/**
 * @param {{ silent?: boolean }} [opts]
 * @returns {{ pass: boolean, failures: string[] }}
 */
export function verify(opts = {}) {
  void opts;
  return { pass: false, failures: ['NOT_IMPLEMENTED: cross-examination engine stub'] };
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const result = verify({ silent: false });
  process.exit(result.pass ? 0 : 1);
}
