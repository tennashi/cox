// Words for what coxd tells in numbers and states. It touches no page.

// The time of day of `at`, in milliseconds since the epoch, as 09:00,
// with its day before it, as 12/01, on another day than today.
function clock(at) {
  const when = new Date(at);
  const two = (number) => String(number).padStart(2, "0");
  const time = `${two(when.getHours())}:${two(when.getMinutes())}`;
  return when.toDateString() === new Date().toDateString()
    ? time : `${two(when.getMonth() + 1)}/${two(when.getDate())} ${time}`;
}

// How far the plan of `steps` has gone, as `2/3`.
function progress(steps) {
  return `${steps.filter((step) => step.state === "completed").length}/${steps.length}`;
}

function working(state) {
  return state === "Busy" || state === "Checking" || state === "Stopping";
}

export { clock, progress, working };
