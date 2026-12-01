import { useEffect, useRef, useState, type FormEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  errorMessage,
  type NewTrip,
  type PaymentMethod,
  type Ruleset,
} from "./types";

const EMPTY = {
  name: "",
  start_date: "",
  end_date: "",
  location: "",
  lodging_cap: "",
  mie_cap: "",
};
type Field = keyof typeof EMPTY;
type Errors = Partial<Record<Field, string>>;

function validate(values: typeof EMPTY): Errors {
  const errors: Errors = {};
  if (!values.name.trim()) errors.name = "Trip name is required.";
  if (!values.start_date) errors.start_date = "Start date is required.";
  if (!values.end_date) errors.end_date = "End date is required.";
  else if (values.start_date && values.end_date < values.start_date)
    errors.end_date = "End date is before start date.";
  if (!values.location.trim()) errors.location = "Location is required.";
  for (const cap of ["lodging_cap", "mie_cap"] as const) {
    const amount = Number(values[cap]);
    if (values[cap].trim() === "" || !Number.isFinite(amount) || amount < 0)
      errors[cap] = "Enter a dollar amount of 0 or more.";
  }
  return errors;
}

export function NewTripModal({
  onClose,
  onCreated,
}: {
  onClose: () => void;
  onCreated: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [values, setValues] = useState(EMPTY);
  const [ruleset, setRuleset] = useState<Ruleset>("JTR");
  const [payment, setPayment] = useState<PaymentMethod>("GTCC");
  const [errors, setErrors] = useState<Errors>({});
  const [failure, setFailure] = useState<string | null>(null);

  useEffect(() => {
    const element = dialog.current;
    if (!element || element.open) return;
    // showModal traps focus and closes on Escape. The test DOM may not have it.
    if (element.showModal) element.showModal();
    else element.setAttribute("open", "");
  }, []);

  function submit(event: FormEvent) {
    event.preventDefault();
    const found = validate(values);
    setErrors(found);
    if (Object.keys(found).length > 0) return;
    const newTrip: NewTrip = {
      name: values.name.trim(),
      start_date: values.start_date,
      end_date: values.end_date,
      location: values.location.trim(),
      ruleset,
      lodging_cap_cents: Math.round(Number(values.lodging_cap) * 100),
      mie_cap_cents: Math.round(Number(values.mie_cap) * 100),
      default_payment_method: payment,
    };
    invoke("create_trip", { newTrip })
      .then(onCreated)
      .catch((e) => setFailure(errorMessage(e)));
  }

  const field = (name: Field, label: string, type = "text") => (
    <div className="field">
      <label className="field">
        <span className="text-caption">{label}</span>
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
      aria-labelledby="new-trip-title"
      onClose={onClose}
    >
      <form className="form" noValidate onSubmit={submit}>
        <h2 id="new-trip-title" className="text-page-title">
          New Trip
        </h2>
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
          <legend className="text-caption">Ruleset</legend>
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
        <div className="form-row">
          {field("lodging_cap", "Daily Lodging Cap ($)", "number")}
          {field("mie_cap", "Daily M&IE Cap ($)", "number")}
        </div>
        <label className="field">
          <span className="text-caption">Default Payment Method</span>
          <select
            className="input"
            value={payment}
            onChange={(e) => setPayment(e.target.value as PaymentMethod)}
          >
            <option value="GTCC">GTCC (Government Card)</option>
            <option value="Personal">Personal Card / Cash</option>
          </select>
        </label>
        <div className="row row-end">
          <button type="button" className="btn btn-ghost" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className="btn btn-primary">
            Create Trip
          </button>
        </div>
      </form>
    </dialog>
  );
}
