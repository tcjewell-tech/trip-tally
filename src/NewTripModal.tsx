import { useEffect, useRef, useState, type FormEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { centsToDollars, formatMoney } from "./money";
import {
  errorMessage,
  isSyncConflict,
  type LoadedTrip,
  type NewTrip,
  type PaymentMethod,
  type PerDiemLookup,
  type Ruleset,
} from "./types";

/** The trip "Trip Settings" is editing. Without one, the form creates a new trip. */
export interface TripEdit {
  tripPath: string;
  trip: NewTrip;
  onSaved: (loaded: LoadedTrip) => void;
}

const EMPTY = {
  name: "",
  start_date: "",
  end_date: "",
  location: "",
  lodging_cap: "",
  mie_cap: "",
};
type Field = keyof typeof EMPTY;
type Errors = Partial<Record<Field | "monthly", string>>;

/** One month's lodging cap while it is being edited: the amount stays typed text until saved. */
interface MonthCap {
  /** `YYYY-MM`, as Rust keys it. */
  month: string;
  cap: string;
}

const isAmount = (text: string) =>
  text.trim() !== "" && Number.isFinite(Number(text)) && Number(text) >= 0;

/** "2027-03" as "March 2027". */
const monthLabel = (month: string) =>
  new Date(Number(month.slice(0, 4)), Number(month.slice(5, 7)) - 1, 1).toLocaleDateString(
    "en-US",
    { month: "long", year: "numeric" },
  );

function validate(values: typeof EMPTY, monthly: MonthCap[]): Errors {
  const errors: Errors = {};
  if (!values.name.trim()) errors.name = "Trip name is required.";
  if (!values.start_date) errors.start_date = "Start date is required.";
  if (!values.end_date) errors.end_date = "End date is required.";
  else if (values.start_date && values.end_date < values.start_date)
    errors.end_date = "End date is before start date.";
  if (!values.location.trim()) errors.location = "Location is required.";
  for (const cap of ["lodging_cap", "mie_cap"] as const) {
    if (!isAmount(values[cap])) errors[cap] = "Enter a dollar amount of 0 or more.";
  }
  if (monthly.some((entry) => !isAmount(entry.cap)))
    errors.monthly = "Enter a dollar amount of 0 or more for every month.";
  return errors;
}

export function NewTripModal({
  onClose,
  onCreated,
  editing,
}: {
  onClose: () => void;
  onCreated?: () => void;
  editing?: TripEdit;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [values, setValues] = useState(() =>
    editing
      ? {
          name: editing.trip.name,
          start_date: editing.trip.start_date,
          end_date: editing.trip.end_date,
          location: editing.trip.location,
          lodging_cap: centsToDollars(editing.trip.lodging_cap_cents),
          mie_cap: centsToDollars(editing.trip.mie_cap_cents),
        }
      : EMPTY,
  );
  const [ruleset, setRuleset] = useState<Ruleset>(editing?.trip.ruleset ?? "JTR");
  const [payment, setPayment] = useState<PaymentMethod>(
    editing?.trip.default_payment_method ?? "GTCC",
  );
  const [errors, setErrors] = useState<Errors>({});
  const [failure, setFailure] = useState<string | null>(null);
  /** A lodging cap for each month, when the rate changes during the trip; empty for one cap. */
  const [monthly, setMonthly] = useState<MonthCap[]>(() =>
    Object.entries(editing?.trip.lodging_caps_by_month ?? {})
      .sort(([a], [b]) => a.localeCompare(b))
      .map(([month, cents]) => ({ month, cap: centsToDollars(cents) })),
  );
  // The ZIP code is only for the lookup; it is not saved with the trip.
  const [zip, setZip] = useState("");
  const [rateNote, setRateNote] = useState<string | null>(null);
  /** Counts lookups, so an answer that arrives after a newer one was asked for is dropped. */
  const lookups = useRef(0);

  /** Asks Rust for GSA's rates and fills the caps. The owner can still type over them. */
  function lookUpRates() {
    lookups.current += 1;
    const asked = lookups.current;
    invoke<PerDiemLookup>("lookup_per_diem", {
      zip: zip.trim(),
      startDate: values.start_date,
      endDate: values.end_date,
    })
      .then((found) => {
        if (asked !== lookups.current) return;
        setValues((current) => ({
          ...current,
          lodging_cap: centsToDollars(found.lodging_cap_cents),
          mie_cap: centsToDollars(found.mie_cap_cents),
        }));
        // One cap cannot hold two monthly rates: when Rust says the rate varies, each
        // month gets its own. A month GSA had no rate for is left empty for the owner
        // to type: no rate is guessed, and the form will not save while it is blank.
        setMonthly(
          found.lodging_varies
            ? found.lodging_by_month.map((entry) => ({
                month: entry.month,
                cap: entry.cap_cents === null ? "" : centsToDollars(entry.cap_cents),
              }))
            : [],
        );
        const unfilled = found.lodging_by_month
          .filter((entry) => entry.cap_cents === null)
          .map((entry) => monthLabel(entry.month));
        setFailure(null);
        setRateNote(
          `${found.city}, ${found.state}: lodging ${formatMoney(found.lodging_cap_cents)}, M&IE ${formatMoney(found.mie_cap_cents)}, fiscal year ${found.fiscal_year}.` +
            (found.standard_rate ? " This is GSA's standard rate for places with no rate of their own." : "") +
            (found.lodging_varies
              ? " The lodging rate changes during this trip, so each month has its own cap below."
              : "") +
            (unfilled.length > 0
              ? ` GSA gave no rate for ${unfilled.join(", ")}: type that cap in below, or choose Use One Cap.`
              : "") +
            (found.mie_varies
              ? " The M&IE rate also changes on October 1. A trip has one Daily M&IE Cap: the rate for the trip's first day is filled in."
              : ""),
        );
      })
      .catch((e) => {
        if (asked !== lookups.current) return;
        setRateNote(null);
        setFailure(errorMessage(e));
      });
  }

  useEffect(() => {
    const element = dialog.current;
    if (!element || element.open) return;
    // showModal traps focus and closes on Escape. The test DOM may not have it.
    if (element.showModal) element.showModal();
    else element.setAttribute("open", "");
  }, []);

  function submit(event: FormEvent) {
    event.preventDefault();
    const found = validate(values, monthly);
    setErrors(found);
    if (Object.keys(found).length > 0) return;
    const newTrip: NewTrip = {
      name: values.name.trim(),
      start_date: values.start_date,
      end_date: values.end_date,
      location: values.location.trim(),
      ruleset,
      lodging_cap_cents: Math.round(Number(values.lodging_cap) * 100),
      lodging_caps_by_month: Object.fromEntries(
        monthly.map((entry) => [entry.month, Math.round(Number(entry.cap) * 100)]),
      ),
      mie_cap_cents: Math.round(Number(values.mie_cap) * 100),
      default_payment_method: payment,
    };
    const saving = editing
      ? invoke<LoadedTrip>("update_trip_setup", {
          tripPath: editing.tripPath,
          tripConfig: newTrip,
        }).then(editing.onSaved)
      : invoke("create_trip", { newTrip }).then(onCreated);
    saving.catch((e) =>
      setFailure(
        isSyncConflict(e)
          ? "This trip was changed outside this window, so nothing was saved. Cancel, choose Reload Latest, then try again."
          : errorMessage(e),
      ),
    );
  }

  const field = (name: Field, label: string, type = "text") => (
    <div className="field">
      <label className="field block">
        <span className="text-label">{label}</span>
        <input
          className="input"
          type={type}
          {...(type === "number" ? { min: 0, step: 0.01 } : {})}
          value={values[name]}
          aria-invalid={errors[name] ? true : undefined}
          aria-describedby={errors[name] ? `${name}-error` : undefined}
          onChange={(e) => setValues({ ...values, [name]: e.target.value })}
        />
      </label>
      {/* Outside the label so the error is a description, not part of the field's name. */}
      {errors[name] && (
        <span id={`${name}-error`} className="field-error">
          {errors[name]}
        </span>
      )}
    </div>
  );

  return (
    <dialog
      ref={dialog}
      className="modal"
      aria-labelledby="trip-form-title"
      onClose={onClose}
    >
      {/* The title and the buttons stay in view; the fields between them scroll. */}
      <form className="modal-frame" noValidate onSubmit={submit}>
        <h2 id="trip-form-title" className="text-page-title">
          {editing ? "Trip Settings" : "New Trip"}
        </h2>
        <div className="form modal-body">
          {failure && (
            <p role="alert" className="banner banner-danger">
              {failure}
            </p>
          )}
          {field("name", "Trip Name")}
          <div className="form-row">
            {field("start_date", "Start Date", "date")}
            {field("end_date", "End Date", "date")}
          </div>
          {field("location", "Location")}
          <fieldset className="field">
            <legend className="text-label">Ruleset</legend>
            <div className="row">
              {(["JTR", "FTR"] as const).map((option) => (
                <label key={option} className="row">
                  <input
                    type="radio"
                    name="ruleset"
                    checked={ruleset === option}
                    onChange={() => setRuleset(option)}
                  />
                  {option}
                </label>
              ))}
            </div>
          </fieldset>
          <div className="field">
            <div className="row flag-note">
              <label className="field block grow">
                <span className="text-label">ZIP Code</span>
                <input
                  className="input"
                  inputMode="numeric"
                  value={zip}
                  aria-describedby="zip-hint"
                  onChange={(e) => setZip(e.target.value)}
                />
              </label>
              <button type="button" className="btn btn-secondary" onClick={lookUpRates}>
                Look Up Rates
              </button>
            </div>
            <span id="zip-hint" className="text-caption">
              Optional. Fills the two caps below from GSA for the lower 48 states and DC. For
              Alaska, Hawaii, territories and foreign trips, type the caps in.
            </span>
            {rateNote && (
              <p role="status" className="banner banner-info">
                {rateNote}
              </p>
            )}
          </div>
          <div className="form-row">
            {field("lodging_cap", "Daily Lodging Cap ($)", "number")}
            {field("mie_cap", "Daily M&IE Cap ($)", "number")}
          </div>
          {monthly.length > 0 && (
            <fieldset className="field">
              <legend className="text-label">Lodging Cap by Month</legend>
              <div className="form-row">
                {monthly.map((entry) => (
                  <label key={entry.month} className="field block">
                    <span className="text-label">{monthLabel(entry.month)} ($)</span>
                    <input
                      className="input"
                      type="number"
                      min={0}
                      step={0.01}
                      value={entry.cap}
                      aria-invalid={errors.monthly && !isAmount(entry.cap) ? true : undefined}
                      aria-describedby={errors.monthly ? "monthly-error" : "monthly-hint"}
                      onChange={(e) =>
                        setMonthly(
                          monthly.map((other) =>
                            other.month === entry.month ? { ...other, cap: e.target.value } : other,
                          ),
                        )
                      }
                    />
                  </label>
                ))}
              </div>
              {errors.monthly && (
                <span id="monthly-error" className="field-error">
                  {errors.monthly}
                </span>
              )}
              <span id="monthly-hint" className="text-caption">
                Each lodging night is checked against the cap for its month. A lodging charge with
                no date uses the Daily Lodging Cap above.
              </span>
              <div className="row">
                <button type="button" className="btn btn-ghost" onClick={() => setMonthly([])}>
                  Use One Cap
                </button>
              </div>
            </fieldset>
          )}
          <label className="field block">
            <span className="text-label">Default Payment Method</span>
            <select
              className="input"
              value={payment}
              onChange={(e) => setPayment(e.target.value as PaymentMethod)}
            >
              <option value="GTCC">GTCC (Government Card)</option>
              <option value="Personal">Personal Card / Cash</option>
            </select>
          </label>
        </div>
        <div className="row row-end">
          <button type="button" className="btn btn-ghost" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className="btn btn-primary">
            {editing ? "Save Changes" : "Create Trip"}
          </button>
        </div>
      </form>
    </dialog>
  );
}
