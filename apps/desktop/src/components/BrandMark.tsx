import mark from "../assets/brand/runnel.svg";

/** Authoritative user-supplied vector artwork, identical in both themes. */
export default function BrandMark() {
  return <span className="runnel-mark" aria-hidden="true"><img src={mark} alt=""/></span>;
}
