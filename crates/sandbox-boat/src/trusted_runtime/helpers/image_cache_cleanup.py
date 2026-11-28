"""Scrub the workload cache paths through no-follow directory descriptors."""

import os

IMAGE_CACHES = ('.cache', '.npm/_cacache', '.cargo/registry/cache')


def image_cache_cleanup(home):
    for cache in IMAGE_CACHES:
        parent, name = os.path.split(os.path.join(home, cache))
        with image_directory(parent, absent=True) as directory:
            if directory is None:
                continue
            info = image_entry(directory, name)
            if info is not None:
                image_remove_entry(directory, name, info)
    return '__SANDBOX_IMAGE_CACHES_CLEANED__'
