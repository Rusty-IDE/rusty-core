// Runs in the page, with the element as `this`. Answers with { why } when it cannot be done.
function (what, text) {
  const element = this.nodeType === Node.TEXT_NODE ? this.parentElement : this;
  if (!element || !element.isConnected) return { why: "It is not on the page any more." };

  const named = (one) => {
    const id = one.id ? "#" + one.id : "";
    const classes = typeof one.className === "string" && one.className.trim()
      ? "." + one.className.trim().split(/\s+/).join(".") : "";
    return "<" + one.tagName.toLowerCase() + id + classes + ">";
  };
  const has_size = (one) => [...one.getClientRects()].find((place) => place.width > 0 && place.height > 0);
  const label = element.labels && element.labels[0];

  // Where to point, in the whole page.
  const place = (strict) => {
    // A box that is drawn by its label has often no size itself.
    const seen = !has_size(element) && label ? label : element;
    seen.scrollIntoView({ block: "center", inline: "center", behavior: "instant" });
    const around = has_size(seen);
    if (!around) return { why: "It is hidden or has no size." };
    let x = around.left + around.width / 2, y = around.top + around.height / 2;
    const root = seen.getRootNode();
    const top = (root.elementFromPoint ? root : document).elementFromPoint(x, y);
    if (strict) {
      if (!top) return { why: "It is outside of what can be seen." };
      const same = seen.contains(top) || top.contains(seen) || [...(element.labels || [])].some((one) => one.contains(top));
      if (!same) return { why: named(top) + " lies over it, so a user could not click it." };
    }
    for (let view = seen.ownerDocument.defaultView; view !== view.parent; view = view.parent) {
      let frame = null;
      try { frame = view.frameElement; } catch { /* of another app */ }
      if (!frame) return { why: "It is in a frame of another app. Open that app with open_page." };
      const edge = frame.getBoundingClientRect();
      x += edge.left + frame.clientLeft;
      y += edge.top + frame.clientTop;
    }
    return { x, y, width: around.width, height: around.height };
  };
  const changed = () => {
    element.dispatchEvent(new Event("input", { bubbles: true }));
    element.dispatchEvent(new Event("change", { bubbles: true }));
  };
  const is_off = () => element.matches(":disabled") || element.closest("[aria-disabled=true]");

  switch (what) {
    case "click":
      if (is_off()) return { why: "It is disabled." };
      if (element.type === "file") return { why: "Files cannot be chosen yet." };
      return place(true);
    case "hover":
      return place(true);
    case "scroll":
      return place(false);
    case "focus":
      element.focus();
      return {};
    case "type": {
      if (is_off()) return { why: "It is disabled." };
      if (element.readOnly) return { why: "It can only be read." };
      if (element.tagName === "INPUT" &&
          ["date", "time", "datetime-local", "month", "week", "color", "range"].includes(element.type)) {
        // Libraries such as React replace the property of the element, and only notice a change through the original one.
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(element, text);
        if (element.value !== text) {
          return { why: "A field of the type " + element.type + " does not take this. It has now: " + element.value };
        }
        changed();
        return { done: true };
      }
      const takes_text = element.tagName === "TEXTAREA" || (element.tagName === "INPUT" &&
        !["checkbox", "radio", "button", "submit", "reset", "file", "image"].includes(element.type));
      if (!takes_text && !element.isContentEditable) return { why: "No text can be typed into it." };
      element.scrollIntoView({ block: "center", behavior: "instant" });
      element.focus();
      if (takes_text) element.select();
      else getSelection().selectAllChildren(element);
      return {};
    }
    case "choose": {
      if (element.tagName !== "SELECT") {
        return { why: "It is no plain list. Click it, and then click the option." };
      }
      if (is_off()) return { why: "It is disabled." };
      const options = [...element.options];
      const option = options.find((one) => one.label.trim() === text) || options.find((one) => one.value === text);
      if (!option) return { why: "It has no such option. It has: " + options.map((one) => one.label.trim()).join(", ") };
      if (option.disabled) return { why: "This option is disabled." };
      element.focus();
      option.selected = true;
      changed();
      return { done: true };
    }
    case "describe": {
      const style = getComputedStyle(element), edge = element.getBoundingClientRect();
      const lines = [named(element)];
      for (const { name, value } of element.attributes) {
        if (name !== "class" && name !== "id") lines.push("attribute " + name + ": " + value.slice(0, 200));
      }
      lines.push(`place: ${Math.round(edge.left)}, ${Math.round(edge.top)}`);
      lines.push(`size: ${Math.round(edge.width)} x ${Math.round(edge.height)}`);
      for (const name of ["display", "visibility", "opacity", "position", "z-index", "overflow", "color",
        "background-color", "font-family", "font-size", "font-weight", "line-height", "text-align", "margin", "padding",
        "border", "border-radius", "box-shadow", "gap", "flex-direction", "align-items", "justify-content",
        "grid-template-columns", "cursor"]) {
        lines.push(name + ": " + style.getPropertyValue(name));
      }
      return { text: lines.join("\n") };
    }
  }
  return { why: "This is not known." };
}
