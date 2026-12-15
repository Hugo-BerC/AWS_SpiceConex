import { useEffect } from 'react';
import { DEFAULT_REGION } from '../regions';

/** When `profile` changes, set the region to the profile's configured one (`aws configure get
 * region`, read by the backend), or eu-west-1 when it has none. The user can change it after.
 * A late answer for an older profile is ignored. Without `loadRegion` nothing happens. */
export function usePreselectRegion(
  profile: string,
  loadRegion: ((profile: string) => Promise<string | null>) | undefined,
  setRegion: (region: string) => void,
): void {
  useEffect(() => {
    if (loadRegion === undefined || profile === '') return;
    let current = true;
    Promise.resolve()
      .then(() => loadRegion(profile))
      .then(
        (r) => {
          if (current) setRegion(r ?? DEFAULT_REGION);
        },
        () => {
          if (current) setRegion(DEFAULT_REGION);
        },
      );
    return () => {
      current = false;
    };
  }, [profile, loadRegion, setRegion]);
}
